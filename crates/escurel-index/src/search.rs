//! Hybrid search across `blocks` — vector + FTS, RRF-fused.
//!
//! ## What this does
//!
//! 1. Embed the query with the indexer's configured `Embedder`.
//! 2. Pull the top-N vector-distance candidates via the `vss`
//!    HNSW index on `blocks.dense_vec`.
//! 3. Pull the top-N BM25 candidates via the `fts` extension on
//!    `blocks.body`.
//! 4. Combine the two rankings via **Reciprocal Rank Fusion**
//!    (`score = Σ 1 / (k_rrf + rank)`, `k_rrf = 60`).
//! 5. Hydrate the top-k fused hits into [`SearchHit`]s by joining
//!    against `pages`.
//!
//! ## FTS freshness
//!
//! The `fts` extension has no incremental refresh
//! (`docs/notes/discovered/2026-05-24-fts-no-refresh-pragma.md`):
//! the BM25 index built at migration time is empty until the
//! caller invokes [`Indexer::refresh_fts`]. Every refresh is O(rows)
//! (~1 ms per page), so it is never run per write. Boot, rebuild and the
//! pack tools call it; the server calls [`Indexer::refresh_fts_if_stale`]
//! on a timer (`ESCUREL_FTS_REFRESH_SECS`, default 30), which rebuilds only
//! when the index changed since the last build (#868). Until then a page
//! written while serving is found by the vector arm only.
//!
//! ## Granularity + post-filter
//!
//! - `granularity = page` collapses the fused ranking to one hit per
//!   page (best-scoring block wins; the block `anchor` is dropped).
//!   `block` (default) returns block hits unchanged.
//! - An optional frontmatter `filter` ([`crate::filter`]) is applied
//!   to each candidate's frontmatter *after* retrieval, before the
//!   top-`k` cut, so a filtered search still returns up to `k` hits.
//!
//! ## What does NOT ship here
//!
//! - The ADR-0001 retrieval-quality gate. That gate requires a
//!   real embedder; M2.2 (EmbeddingGemma) lands the embedder,
//!   then the gate is the first thing to run before production.

use std::collections::{HashMap, HashSet};

use escurel_md::PageKind;

use crate::indexer::BLOCKS_DENSE_VEC_DIM;
use crate::{Indexer, IndexerError};

/// Result granularity for [`Indexer::search_with`]. `Block` returns one
/// hit per matching block; `Page` collapses adjacent block hits to one
/// per page (the best-scoring block wins, its `anchor` dropped).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Granularity {
    #[default]
    Block,
    Page,
}

impl Granularity {
    /// Parse the wire value (`"page"` → `Page`, anything else →
    /// `Block`). Empty / unknown defaults to `Block`, matching the
    /// protocol default.
    #[must_use]
    pub fn from_arg(s: &str) -> Self {
        if s.eq_ignore_ascii_case("page") {
            Self::Page
        } else {
            Self::Block
        }
    }

    /// Wire string reported back in the search response.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Page => "page",
        }
    }
}

/// Active retrieval mode for a search call, surfaced so callers know whether
/// semantic vector retrieval participated (`"hybrid"`) or was skipped because
/// the active embedder is `ZeroEmbedder` (`"fts_only"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetrievalMode {
    Hybrid,
    FtsOnly,
}

impl RetrievalMode {
    /// Wire string (`"hybrid"` or `"fts_only"`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::FtsOnly => "fts_only",
        }
    }
}

/// Output of [`Indexer::search_with_mode`], pairing the ranked hits with the
/// [`RetrievalMode`] used to compute them.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub retrieval_mode: RetrievalMode,
}

/// One block-granularity hit. Shape mirrors `Hit` in
/// `docs/spec/protocol.md §Shared types`.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub page_id: String,
    pub slug: Option<String>,
    pub skill: String,
    pub page_kind: PageKind,
    pub anchor: Option<String>,
    pub snippet: String,
    /// RRF-fused score.
    pub score: f64,
    /// Absolute vector cosine similarity to the query (0..1), independent of
    /// the RRF rank. 0 for a hit that entered only via the BM25 arm (outside
    /// the vector candidate pool). Lets callers show an honest relevance and
    /// cut weak matches; the optional similarity floor uses the same measure.
    pub similarity: f64,
    /// Frontmatter projected as a JSON object.
    pub frontmatter_excerpt: serde_json::Value,
}

/// Minimum vector cosine similarity a candidate must clear to enter the vector
/// arm — drops off-topic nearest-neighbours that the unbounded KNN would
/// otherwise pad into the result set (and, after RRF, present as high-relevance).
/// `ESCUREL_SEARCH_MIN_SIMILARITY` (unset = no floor, the shipped default; BM25
/// matches are never affected). 12-factor: env overrides the default.
fn min_similarity() -> f64 {
    std::env::var("ESCUREL_SEARCH_MIN_SIMILARITY")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(f64::NEG_INFINITY)
}

/// German stopwords (snowball list) loaded into the FTS index so common
/// function words don't dominate BM25. Lowercase; the tokenizer lowercases
/// first. No apostrophes, so safe to inline into the INSERT.
const GERMAN_STOPWORDS: &[&str] = &[
    "aber",
    "alle",
    "allem",
    "allen",
    "aller",
    "alles",
    "als",
    "also",
    "am",
    "an",
    "ander",
    "andere",
    "anderem",
    "anderen",
    "anderer",
    "anderes",
    "anderm",
    "andern",
    "anderr",
    "anders",
    "auch",
    "auf",
    "aus",
    "bei",
    "bin",
    "bis",
    "bist",
    "da",
    "damit",
    "dann",
    "der",
    "den",
    "des",
    "dem",
    "die",
    "das",
    "dass",
    "daß",
    "derselbe",
    "derselben",
    "denselben",
    "desselben",
    "demselben",
    "dieselbe",
    "dieselben",
    "dasselbe",
    "dazu",
    "dein",
    "deine",
    "deinem",
    "deinen",
    "deiner",
    "deines",
    "denn",
    "derer",
    "dessen",
    "dich",
    "dir",
    "du",
    "dies",
    "diese",
    "diesem",
    "diesen",
    "dieser",
    "dieses",
    "doch",
    "dort",
    "durch",
    "ein",
    "eine",
    "einem",
    "einen",
    "einer",
    "eines",
    "einig",
    "einige",
    "einigem",
    "einigen",
    "einiger",
    "einiges",
    "einmal",
    "er",
    "ihn",
    "ihm",
    "es",
    "etwas",
    "euer",
    "eure",
    "eurem",
    "euren",
    "eurer",
    "eures",
    "für",
    "gegen",
    "gewesen",
    "hab",
    "habe",
    "haben",
    "hat",
    "hatte",
    "hatten",
    "hier",
    "hin",
    "hinter",
    "ich",
    "mich",
    "mir",
    "ihr",
    "ihre",
    "ihrem",
    "ihren",
    "ihrer",
    "ihres",
    "euch",
    "im",
    "in",
    "indem",
    "ins",
    "ist",
    "jede",
    "jedem",
    "jeden",
    "jeder",
    "jedes",
    "jene",
    "jenem",
    "jenen",
    "jener",
    "jenes",
    "jetzt",
    "kann",
    "kein",
    "keine",
    "keinem",
    "keinen",
    "keiner",
    "keines",
    "können",
    "könnte",
    "machen",
    "man",
    "manche",
    "manchem",
    "manchen",
    "mancher",
    "manches",
    "mein",
    "meine",
    "meinem",
    "meinen",
    "meiner",
    "meines",
    "mit",
    "muss",
    "musste",
    "nach",
    "nicht",
    "nichts",
    "noch",
    "nun",
    "nur",
    "ob",
    "oder",
    "ohne",
    "sehr",
    "sein",
    "seine",
    "seinem",
    "seinen",
    "seiner",
    "seines",
    "selbst",
    "sich",
    "sie",
    "so",
    "solche",
    "solchem",
    "solchen",
    "solcher",
    "solches",
    "soll",
    "sollte",
    "sondern",
    "sonst",
    "über",
    "um",
    "und",
    "uns",
    "unse",
    "unsem",
    "unsen",
    "unser",
    "unses",
    "unter",
    "viel",
    "vom",
    "von",
    "vor",
    "während",
    "war",
    "waren",
    "warst",
    "was",
    "weg",
    "weil",
    "weiter",
    "welche",
    "welchem",
    "welchen",
    "welcher",
    "welches",
    "wenn",
    "werde",
    "werden",
    "wie",
    "wieder",
    "will",
    "wir",
    "wird",
    "wirst",
    "wo",
    "wollen",
    "wollte",
    "würde",
    "würden",
    "zu",
    "zum",
    "zur",
    "zwar",
    "zwischen",
];

/// Reciprocal Rank Fusion constant. 60 is the canonical default;
/// later PRs may make this tunable.
const K_RRF: f64 = 60.0;

/// How many vector / FTS candidates to retrieve before fusing.
/// Sized at `4 × k` (capped at 200) — empirically enough for the
/// two rankings to overlap on the high-quality hits without
/// dragging in noise.
fn candidate_pool(k: usize) -> usize {
    (k.saturating_mul(4)).clamp(20, 200)
}

impl Indexer {
    /// Rebuild the FTS index over the current `blocks` rows.
    ///
    /// The fts extension has no incremental refresh; callers
    /// must rebuild after a batch of writes so [`Self::search`]
    /// sees new bodies. Production callers typically trigger
    /// this from a debounce / compact job
    /// (`docs/notes/discovered/2026-05-24-fts-no-refresh-pragma.md`);
    /// tests call it directly between seeding and search.
    /// [`Self::refresh_fts`] when the index changed since the last build (#868);
    /// `false` (and no work) when it did not. The `fts` extension has no
    /// incremental refresh, so without this a page written while serving stayed
    /// out of the BM25 arm until the next restart. The server calls it on a timer
    /// (`ESCUREL_FTS_REFRESH_SECS`). A full rebuild is ~1 ms per page.
    pub async fn refresh_fts_if_stale(&self) -> Result<bool, IndexerError> {
        if self.fts_epoch.load(std::sync::atomic::Ordering::Acquire) == self.mutation_epoch() {
            return Ok(false);
        }
        self.refresh_fts().await?;
        Ok(true)
    }

    pub async fn refresh_fts(&self) -> Result<(), IndexerError> {
        let conn = self.conn.lock().await;
        // Read BEFORE the build: a write that lands after this (it waits for the
        // lock) bumps the epoch again, so the next stale check rebuilds.
        let epoch = self.mutation_epoch();
        // German full-text config (the corpus + UI are German): the snowball
        // `german` stemmer, a German stopword list (so function words like
        // der/die/von/bei don't pollute BM25), and an `ignore` regex that KEEPS
        // umlauts + digits (the old `[^a-z]` deleted ä/ö/ü/ß and Drs-numbers,
        // mangling German tokens). `lower = 1` lowercases first, so the lower-
        // case umlaut class suffices.
        let values: String = GERMAN_STOPWORDS
            .iter()
            .map(|w| format!("('{w}')"))
            .collect::<Vec<_>>()
            .join(",");
        conn.execute_batch(&format!(
            "CREATE OR REPLACE TABLE german_stopwords(sw VARCHAR); \
             INSERT INTO german_stopwords VALUES {values};"
        ))?;
        // `context` (the structural situating prefix, GH #216) is indexed
        // alongside `body` so contextual BM25 sees it; `match_bm25` searches
        // all indexed fields by default, so the query side is unchanged.
        conn.execute_batch(
            "PRAGMA create_fts_index('blocks', 'block_id', 'body', 'context', \
             stemmer = 'german', stopwords = 'german_stopwords', \
             ignore = '(\\.|[^a-z0-9äöüß])+', lower = 1, overwrite = 1);",
        )?;
        // CHECKPOINT, for the reason `Migrator::ensure_write_attribution`
        // documents at length: an operation DuckDB cannot replay from the WAL
        // is a live grenade — the process that ran it keeps working, and the
        // NEXT process to open the file fails to start.
        //
        // `overwrite = 1` drops the existing `fts_main_blocks` schema before
        // recreating it, and replay cannot perform that drop:
        //
        //   Failure while replaying WAL file "…/escurel.duckdb.wal":
        //   Cannot drop entry "fts_main_blocks" because there are entries
        //   that depend on it.
        //
        // Observed against a real tenant: an index rebuilt from the lanes
        // served queries perfectly, and the gateway then refused to boot
        // afterwards — every restart needing the index deleted and rebuilt.
        // Folding it into the database file and truncating the WAL leaves
        // nothing to replay.
        conn.execute_batch("CHECKPOINT;")?;
        self.fts_epoch
            .store(epoch, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    /// Hybrid block search with default granularity (`Block`) and no
    /// frontmatter post-filter. Thin wrapper over [`Self::search_with`]
    /// kept for the many internal callers that don't need the extra
    /// knobs.
    pub async fn search(
        &self,
        q: &str,
        k: usize,
        page_kind: Option<PageKind>,
        skill: Option<&str>,
        as_of: Option<&str>,
        scenario: Option<&str>,
    ) -> Result<Vec<SearchHit>, IndexerError> {
        self.search_with(
            q,
            k,
            page_kind,
            skill,
            as_of,
            scenario,
            Granularity::Block,
            None,
            None,
            &[],
        )
        .await
    }

    /// Active retrieval mode for this indexer's current embedder:
    /// [`RetrievalMode::FtsOnly`] when [`Embedder::is_semantic`] is `false`,
    /// [`RetrievalMode::Hybrid`] otherwise.
    #[must_use]
    pub fn retrieval_mode(&self) -> RetrievalMode {
        if self.embedder.is_semantic() {
            RetrievalMode::Hybrid
        } else {
            RetrievalMode::FtsOnly
        }
    }

    /// Hybrid (or FTS-only) block/page search returning [`SearchHit`]s ordered
    /// by RRF-fused (or pure BM25) score descending.
    ///
    /// SQL-pushed filters narrow both the vector and FTS sides before
    /// fusion (`page_kind`, `skill`, `as_of`, `scenario`). The
    /// `filter` object is a frontmatter post-filter applied after
    /// hydration (see [`crate::filter`]); `granularity` controls
    /// block- vs page-level collapse.
    ///
    /// `hidden_skills` names skills whose INSTANCES a search that names no
    /// `skill` and no `page_id` leaves out (their `search: {hidden: true}`,
    /// [`crate::search_visibility`]); their skill pages stay in. Ignored when
    /// `skill` or `page_id` is set.
    #[allow(clippy::too_many_arguments)]
    pub async fn search_with(
        &self,
        q: &str,
        k: usize,
        page_kind: Option<PageKind>,
        skill: Option<&str>,
        as_of: Option<&str>,
        scenario: Option<&str>,
        granularity: Granularity,
        filter: Option<&serde_json::Value>,
        page_id: Option<&str>,
        hidden_skills: &[&str],
    ) -> Result<Vec<SearchHit>, IndexerError> {
        self.search_with_mode(
            q,
            k,
            page_kind,
            skill,
            as_of,
            scenario,
            granularity,
            filter,
            page_id,
            hidden_skills,
        )
        .await
        .map(|res| res.hits)
    }

    /// Like [`Self::search_with`], but also returns the [`RetrievalMode`]
    /// (`"hybrid"` vs `"fts_only"`).
    ///
    /// When the active embedder is `ZeroEmbedder` (`model_id == "zero"`), the
    /// vector RRF arm is skipped completely so constant/zero vectors never
    /// pollute BM25 rankings or fabricate cosine similarities.
    #[allow(clippy::too_many_arguments)]
    pub async fn search_with_mode(
        &self,
        q: &str,
        k: usize,
        page_kind: Option<PageKind>,
        skill: Option<&str>,
        as_of: Option<&str>,
        scenario: Option<&str>,
        granularity: Granularity,
        filter: Option<&serde_json::Value>,
        page_id: Option<&str>,
        hidden_skills: &[&str],
    ) -> Result<SearchResult, IndexerError> {
        let mut retrieval_mode = self.retrieval_mode();
        if k == 0 {
            return Ok(SearchResult {
                hits: Vec::new(),
                retrieval_mode,
            });
        }

        // 1. Embed query only when semantic retrieval is active (outside the
        // mutex — read-only, no ordering hazard like the write path had).
        // If query embedding fails (rate limit, outage), warn and degrade to
        // FTS-only so lexical retrieval stays available.
        let q_vec = if retrieval_mode == RetrievalMode::Hybrid {
            match self.embedder.embed(&[q]).await {
                Ok(q_embeddings) => {
                    let q_vec = q_embeddings.into_iter().next().ok_or_else(|| {
                        IndexerError::Embed(escurel_embed::EmbedError::Backend(
                            "embedder returned no vectors for the query".to_owned(),
                        ))
                    })?;
                    if q_vec.len() != BLOCKS_DENSE_VEC_DIM {
                        return Err(IndexerError::EmbedderDimMismatch {
                            expected: BLOCKS_DENSE_VEC_DIM,
                            got: q_vec.len(),
                        });
                    }
                    Some(q_vec)
                }
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        model_id = %self.embedder.model_id(),
                        "query embedding failed; degrading search to FTS-only"
                    );
                    retrieval_mode = RetrievalMode::FtsOnly;
                    None
                }
            }
        } else {
            None
        };

        // 2. Build filter SQL + params shared by both halves.
        let (filter_sql, filter_params) =
            build_filters(page_kind, skill, as_of, scenario, page_id, hidden_skills);
        let n_candidates = candidate_pool(k);

        let conn = self.conn.lock().await;

        // 3. Vector candidates (skipped in FTS-only mode). Keep cosine distance
        // so we can expose absolute similarity and drop weak neighbours below
        // the configured floor before they earn an RRF rank.
        let mut sim_by_block: HashMap<String, f64> = HashMap::new();
        let mut vec_ranked: Vec<String> = Vec::new();
        if let Some(q_vec) = q_vec.as_deref() {
            let q_lit = crate::indexer::format_vector_literal(q_vec);
            let vec_limit = if page_id.is_some() {
                String::new()
            } else {
                format!(" LIMIT {n_candidates}")
            };
            let vec_sql = format!(
                "SELECT block_id, \
                        array_cosine_distance(dense_vec, {q_lit}::FLOAT[{BLOCKS_DENSE_VEC_DIM}]) AS dist \
                 FROM blocks \
                 WHERE 1=1{filter_sql} \
                 ORDER BY dist{vec_limit}",
            );
            let floor = if page_id.is_some() {
                f64::NEG_INFINITY
            } else {
                min_similarity()
            };
            let vec_pairs = if self.retrieval.two_pass() && page_id.is_none() {
                two_pass_vec_ranking(
                    &conn,
                    q_vec,
                    &filter_sql,
                    &filter_params,
                    self.retrieval.coarse_dim(),
                    self.retrieval.coarse_candidates(),
                    n_candidates,
                )?
            } else {
                run_vec_ranking(&conn, &vec_sql, &filter_params)?
            };

            for (block_id, dist) in vec_pairs {
                let sim = 1.0 - dist;
                if sim < floor {
                    continue;
                }
                sim_by_block.insert(block_id.clone(), sim);
                vec_ranked.push(block_id);
            }
        }

        // 4. FTS candidates.
        let fts_sql = format!(
            "SELECT block_id FROM blocks \
             WHERE fts_main_blocks.match_bm25(block_id, ?) IS NOT NULL{filter_sql} \
             ORDER BY fts_main_blocks.match_bm25(block_id, ?) DESC \
             LIMIT {n_candidates}",
        );
        let fts_ranked = run_fts_ranking(&conn, &fts_sql, q, &filter_params)?;

        // 5. RRF fusion (pure BM25 rank order when `vec_ranked` is empty).
        let mut scores: HashMap<String, f64> = HashMap::new();
        accumulate_rrf(&mut scores, &vec_ranked);
        accumulate_rrf(&mut scores, &fts_ranked);
        let mut ranked: Vec<(String, f64)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        // 6. Hydrate all ranked candidates in ONE bulk query, then
        // walk `ranked` to assemble hits in rank order — applying the
        // frontmatter post-filter and page collapse as we go, stopping
        // once we have `k` hits. Filtering before the cut (rather than
        // after a `truncate(k)`) keeps a filtered search returning up
        // to `k`. The bulk fetch replaces a per-candidate query_row.
        let block_ids: Vec<&str> = ranked.iter().map(|(id, _)| id.as_str()).collect();
        let hydrated = hydrate_blocks(&conn, &block_ids)?;
        let mut hits = Vec::with_capacity(k);
        let mut seen_pages: HashSet<String> = HashSet::new();
        for (block_id, score) in ranked {
            if hits.len() >= k {
                break;
            }
            let Some(parts) = hydrated.get(&block_id) else {
                continue;
            };
            let similarity = sim_by_block.get(&block_id).copied().unwrap_or(0.0);
            let hit = parts.clone().into_hit(score, similarity);
            if let Some(f) = filter
                && !crate::filter::matches_filter(f, &hit.frontmatter_excerpt)
            {
                continue;
            }
            match granularity {
                Granularity::Block => hits.push(hit),
                // One hit per page: the first (best-scoring) block wins;
                // the block anchor is dropped for a page-level hit.
                Granularity::Page => {
                    if seen_pages.insert(hit.page_id.clone()) {
                        hits.push(SearchHit {
                            anchor: None,
                            ..hit
                        });
                    }
                }
            }
        }
        Ok(SearchResult {
            hits,
            retrieval_mode,
        })
    }
}

/// A search that names no `skill` and no `page_id`: the scope in which system
/// skills and the instances of `search: {hidden: true}` skills are left out.
/// One rule for every lane, so the native lane and the server's other lanes
/// cannot disagree.
#[must_use]
pub fn is_default_scope(skill: Option<&str>, page_id: Option<&str>) -> bool {
    skill.is_none() && page_id.is_none()
}

/// Build the shared `WHERE` tail (page-type, skill, `as_of`, and
/// `scenario`) plus the bind params in `?` order. `as_of` keeps blocks
/// born at or before the cut (`blocks.at_ts <= ?`); untimed blocks
/// (`at_ts IS NULL`) stay visible so skills and non-event pages never
/// drop out of search. `scenario` keeps base blocks (and the overlay's
/// when set); base-only when `None`.
fn build_filters(
    page_kind: Option<PageKind>,
    skill: Option<&str>,
    as_of: Option<&str>,
    scenario: Option<&str>,
    page_id: Option<&str>,
    hidden_skills: &[&str],
) -> (String, Vec<String>) {
    let mut sql = String::new();
    let mut params = Vec::new();
    // Scope both arms to a single page — lets a caller score *that* document's
    // blocks against the query (the relevance heatmap), instead of relying on
    // the document ranking in the global top-k.
    if let Some(pid) = page_id {
        sql.push_str(" AND blocks.page_id = ?");
        params.push(pid.to_owned());
    }
    if let Some(pt) = page_kind {
        sql.push_str(" AND blocks.page_type = ?");
        params.push(
            match pt {
                PageKind::Skill => "skill",
                PageKind::Instance => "instance",
            }
            .to_owned(),
        );
    }
    if let Some(s) = skill {
        sql.push_str(" AND blocks.skill = ?");
        params.push(s.to_owned());
    }
    if is_default_scope(skill, page_id) {
        // escurel's system skills are seeded into every tenant and outranked its
        // content in a free-text search (#845). A search that names no skill and
        // no page leaves them out here, in both ranking arms, so the top-k is
        // filled with tenant content. `skill:` (or `page_id`) brings them back;
        // `resolve` / `expand` / `list_skills` always reach them.
        let ids: Vec<&str> = crate::system_skills::SYSTEM_SKILLS
            .iter()
            .map(|s| s.id)
            .collect();
        sql.push_str(&format!(
            " AND blocks.skill NOT IN ({})",
            vec!["?"; ids.len()].join(", ")
        ));
        params.extend(ids.iter().map(|id| (*id).to_owned()));
        // A skill may keep its INSTANCES out of the same default search
        // (`search: {hidden: true}`); its skill page is catalogue and stays.
        if !hidden_skills.is_empty() {
            sql.push_str(&format!(
                " AND (blocks.page_type = 'skill' OR blocks.skill NOT IN ({}))",
                vec!["?"; hidden_skills.len()].join(", ")
            ));
            params.extend(hidden_skills.iter().map(|id| (*id).to_owned()));
        }
    }
    if let Some(ts) = as_of {
        sql.push_str(" AND (blocks.at_ts <= ? OR blocks.at_ts IS NULL)");
        params.push(ts.to_owned());
    }
    match scenario {
        Some(sc) => {
            sql.push_str(" AND (blocks.scenario = ? OR blocks.scenario IS NULL)");
            params.push(sc.to_owned());
        }
        None => sql.push_str(" AND blocks.scenario IS NULL"),
    }
    (sql, params)
}

/// Vector ranking that also returns the cosine distance per block (col 1), so
/// the caller can derive an absolute similarity and apply the floor.
fn run_vec_ranking(
    conn: &duckdb::Connection,
    sql: &str,
    filter_params: &[String],
) -> Result<Vec<(String, f64)>, IndexerError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(duckdb::params_from_iter(filter_params.iter()), |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Matryoshka two-pass vector ranking (issue #218, truncate-on-read variant).
///
/// Pass 1 (coarse): rank all filtered blocks by cosine distance on the first
/// `coarse_dim` components of `dense_vec` (the Matryoshka prefix), keeping the
/// nearest `coarse_candidates` block ids. No extra storage — the prefix is
/// sliced from the existing full vector on read.
///
/// Pass 2 (full): rescore ONLY that shortlist at the full dimension and return
/// the nearest `n_candidates` as `(block_id, full_dim_distance)` — the same
/// shape `run_vec_ranking` returns, so the caller's similarity-floor + RRF path
/// is unchanged. Because pass 2 is exact, the result equals single-pass ranking
/// restricted to the shortlist (identical when the shortlist covers the
/// relevant set).
///
/// The coarse pass is a (cheaper-per-row) scan at `coarse_dim`, not an ANN
/// index lookup — a second low-dimension HNSW index is the higher-throughput
/// alternative, deferred. Runtime values are bound; identifiers (`coarse_dim`,
/// limits) are integers formatted into the SQL, never caller input.
#[allow(clippy::too_many_arguments)]
fn two_pass_vec_ranking(
    conn: &duckdb::Connection,
    q_vec: &[f32],
    filter_sql: &str,
    filter_params: &[String],
    coarse_dim: usize,
    coarse_candidates: usize,
    n_candidates: usize,
) -> Result<Vec<(String, f64)>, IndexerError> {
    let full_dim = q_vec.len();
    let q_full = crate::indexer::format_vector_literal(q_vec);
    let q_coarse = crate::indexer::format_vector_literal(&q_vec[..coarse_dim]);

    // Pass 1: coarse shortlist on the truncated prefix.
    let coarse_sql = format!(
        "SELECT block_id, \
                array_cosine_distance(\
                    CAST(dense_vec[1:{coarse_dim}] AS FLOAT[{coarse_dim}]), \
                    {q_coarse}::FLOAT[{coarse_dim}]) AS dist \
         FROM blocks \
         WHERE 1=1{filter_sql} \
         ORDER BY dist LIMIT {coarse_candidates}",
    );
    let shortlist: Vec<String> = run_vec_ranking(conn, &coarse_sql, filter_params)?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if shortlist.is_empty() {
        return Ok(Vec::new());
    }

    // Pass 2: exact full-dimension rescore of the shortlist.
    let placeholders = std::iter::repeat_n("?", shortlist.len())
        .collect::<Vec<_>>()
        .join(",");
    let full_sql = format!(
        "SELECT block_id, \
                array_cosine_distance(dense_vec, {q_full}::FLOAT[{full_dim}]) AS dist \
         FROM blocks \
         WHERE block_id IN ({placeholders}) \
         ORDER BY dist LIMIT {n_candidates}",
    );
    run_vec_ranking(conn, &full_sql, &shortlist)
}

fn run_fts_ranking(
    conn: &duckdb::Connection,
    sql: &str,
    q: &str,
    filter_params: &[String],
) -> Result<Vec<String>, IndexerError> {
    // Param order mirrors the SQL: the match_bm25 query term, then the
    // shared filter binds, then the match_bm25 term again for ORDER BY.
    let mut binds: Vec<String> = Vec::with_capacity(filter_params.len() + 2);
    binds.push(q.to_owned());
    binds.extend_from_slice(filter_params);
    binds.push(q.to_owned());
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), |r| r.get(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn accumulate_rrf(scores: &mut HashMap<String, f64>, ranked: &[String]) {
    for (rank, block_id) in ranked.iter().enumerate() {
        let contrib = 1.0 / (K_RRF + rank as f64 + 1.0);
        *scores.entry(block_id.clone()).or_insert(0.0) += contrib;
    }
}

/// The score-independent fields of a search hit, hydrated once per
/// candidate block. [`into_hit`](Self::into_hit) stamps the RRF score
/// on at assembly time.
#[derive(Clone)]
struct HydratedBlock {
    page_id: String,
    slug: Option<String>,
    skill: String,
    page_kind: PageKind,
    anchor: Option<String>,
    snippet: String,
    frontmatter_excerpt: serde_json::Value,
}

impl HydratedBlock {
    fn into_hit(self, score: f64, similarity: f64) -> SearchHit {
        SearchHit {
            page_id: self.page_id,
            slug: self.slug,
            skill: self.skill,
            page_kind: self.page_kind,
            anchor: self.anchor,
            snippet: self.snippet,
            score,
            similarity,
            frontmatter_excerpt: self.frontmatter_excerpt,
        }
    }
}

/// Bulk-hydrate every candidate block in a single `IN (…)` query,
/// keyed by `block_id`. Replaces the per-candidate `query_row`; the
/// caller walks the ranked list and assembles hits in rank order.
/// Replicates the original column set + NULL handling exactly (empty
/// `anchor` is normalised to `None`).
fn hydrate_blocks(
    conn: &duckdb::Connection,
    block_ids: &[&str],
) -> Result<HashMap<String, HydratedBlock>, IndexerError> {
    let mut out = HashMap::with_capacity(block_ids.len());
    if block_ids.is_empty() {
        return Ok(out);
    }
    let placeholders = std::iter::repeat_n("?", block_ids.len())
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT b.block_id, b.page_id, b.anchor, b.body, p.slug, p.skill, p.page_type, \
                p.frontmatter::VARCHAR \
         FROM blocks b JOIN pages p USING (page_id) WHERE b.block_id IN ({placeholders})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(duckdb::params_from_iter(block_ids.iter()))?;
    while let Some(r) = rows.next()? {
        let block_id: String = r.get(0)?;
        let page_id: String = r.get(1)?;
        let anchor: Option<String> = r.get(2)?;
        let body: String = r.get(3)?;
        let slug: Option<String> = r.get(4)?;
        let skill: String = r.get(5)?;
        let page_kind_str: String = r.get(6)?;
        let fm_json: String = r.get(7)?;
        let page_kind = match page_kind_str.as_str() {
            "skill" => PageKind::Skill,
            _ => PageKind::Instance,
        };
        let frontmatter_excerpt: serde_json::Value = serde_json::from_str(&fm_json)?;
        out.insert(
            block_id,
            HydratedBlock {
                page_id,
                slug,
                skill,
                page_kind,
                anchor: anchor.filter(|a| !a.is_empty()),
                snippet: snippet_from_body(&body),
                frontmatter_excerpt,
            },
        );
    }
    Ok(out)
}

pub(crate) fn snippet_from_body(body: &str) -> String {
    // Cheap snippet: first ~200 chars, trimmed at a word boundary
    // when possible. Real query-aware snippet generation lands
    // later — agents currently get enough context from the full
    // body via `expand` if they want more.
    const MAX_CHARS: usize = 200;
    let char_indices: Vec<_> = body.char_indices().collect();
    if char_indices.len() <= MAX_CHARS {
        return body.trim().to_owned();
    }
    let limit_byte_idx = char_indices[MAX_CHARS].0;
    let sliced = &body[..limit_byte_idx];
    let cut = sliced.rfind(char::is_whitespace).unwrap_or(limit_byte_idx);
    let mut s = body[..cut].trim().to_owned();
    s.push('…');
    s
}

#[cfg(test)]
mod tests {
    use super::snippet_from_body;

    #[test]
    fn snippet_does_not_panic_on_multibyte_truncation() {
        // A >200-char body of 3-byte chars: the old `body[..200]` sliced mid
        // UTF-8 char and panicked. The fix truncates on a char boundary.
        let body = "☃".repeat(201); // 201 chars, 603 bytes
        let s = snippet_from_body(&body);
        assert!(s.ends_with('…'));
        assert!(s.starts_with('☃'));
    }

    #[test]
    fn snippet_short_body_returned_verbatim() {
        assert_eq!(snippet_from_body("  hi there  "), "hi there");
    }

    #[test]
    fn run_vec_ranking_propagates_row_type_mismatch_error() {
        let conn = duckdb::Connection::open_in_memory().unwrap();
        let err = super::run_vec_ranking(&conn, "SELECT 'b1', 'not-a-float'", &[])
            .expect_err("type mismatch row error must propagate, not be swallowed");
        assert!(matches!(err, crate::IndexerError::Duckdb(_)), "{err:?}");
    }

    #[test]
    fn run_fts_ranking_propagates_row_type_mismatch_error() {
        let conn = duckdb::Connection::open_in_memory().unwrap();
        let err = super::run_fts_ranking(
            &conn,
            "SELECT NULL::VARCHAR WHERE ? IS NOT NULL AND ? IS NOT NULL",
            "q",
            &[],
        )
        .expect_err("NULL non-null string row error must propagate, not be swallowed");
        assert!(matches!(err, crate::IndexerError::Duckdb(_)), "{err:?}");
    }
}
