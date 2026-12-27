# Embeddings, DuckIR & Hybrid Search

Escurel runs on **DuckDB 2.0.1** with **DuckIR** (`USING DUCKIR_VSS`) for vector search and DuckDB
**FTS** (BM25) for full-text search, fused with Reciprocal Rank Fusion (RRF). Semantic embeddings
are completely optional: out of the box, Escurel works at `$0` with zero network egress in clean
FTS-only mode.

---

## 1. Choosing an Embedding Provider

| Provider | `--provider` / `ESCUREL_EMBEDDING_PROVIDER` | API Key Env Var(s) | Cost & Privacy | Retrieval Mode |
|---|---|---|---|---|
| **Zero (default)** | `zero` | None | `$0`, 100% offline | `fts_only` (BM25) |
| **Google Gemini** | `gemini` | `ESCUREL_GEMINI_API_KEY` or `GEMINI_API_KEY` | Hosted API (`x-goog-api-key` header) | `hybrid` (DuckIR + BM25) |
| **OpenAI** | `openai` | `ESCUREL_OPENAI_API_KEY` or `OPENAI_API_KEY` | Hosted API | `hybrid` (DuckIR + BM25) |
| **OpenRouter** | `openrouter` | `ESCUREL_OPENROUTER_API_KEY` or `OPENROUTER_API_KEY` | Hosted API | `hybrid` (DuckIR + BM25) |
| **Local BERT (`embeddinggemma`)** | `embeddinggemma` | None (requires `--features embeddinggemma` build + local model) | `$0`, air-gapped | `hybrid` (DuckIR + BM25) |

Set the provider when initializing a workspace:

```sh
export GEMINI_API_KEY="..."
escurel init --pack personal-kb --provider gemini
escurel up
```

Or save a key safely into OS app data (`<data_dir>/secrets/<provider>.key`, mode `0600` on Unix)
via `escurel embedding set --provider <p> --api-key-file <path>`. You can also edit `[embedding]` in
your OS `config.toml` and restart (`escurel down && escurel up`).

To read a key from a file you manage (for example a mounted secret), point the server at it. A key
file takes precedence over the key variables in the table:

| Env var | Used by |
|---|---|
| `ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE` | `gemini` |
| `ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE` | `openai`, `openrouter` |

**Escurel Desktop** proposes keys it finds in `GEMINI_API_KEY`, `GOOGLE_API_KEY`, `OPENAI_API_KEY`,
or `OPENROUTER_API_KEY`. On save, it stores the key privately as a `0600` file in OS app data, never
inside `~/Escurel/`. See [Escurel Desktop UI — Search & Models](desktop-ui.md#search--models).

---

## 2. Clean FTS-Only Fallback & Live Visibility

If you configure `zero` — or configure a hosted provider without its API key present in the daemon's
environment — Escurel does **not** crash or silently pretend semantic search is active:

- Vector indexing is skipped cleanly (`ESCUREL_INDEX_VECTOR=duckir` loads DuckIR only when
  `Embedder::is_semantic()` is true; setting `ESCUREL_INDEX_VECTOR=none` also forces FTS-only).
- `GET /readyz` (and `/w/<name>/readyz`) explicitly reports:
  - `components.embedding_provider`: `"zero"`, `"gemini"`, `"openai"`, `"openrouter"`, …
  - `components.retrieval_mode`: `"fts_only"` or `"hybrid"`
  - `components.semantic_search`: `false` or `true`
  - `notices`: includes `"semantic_search_disabled"` when running in `fts_only` mode.
- `escurel doctor --format table` and `escurel ui` display the live retrieval mode directly.

### When the provider rejects the key or is unreachable

A key can be present and still be wrong. Escurel therefore makes one short test call to a hosted
provider before it trusts it with your pages:

- **On local boot,** a failed test call degrades the workspace to `fts_only` instead of failing
  startup.
- **During `embedding_reload`,** a failed test call refuses the change. The previously active
  embedder stays in use, and the tool's response carries the diagnostic.

After a degraded boot, `/readyz` explains the cause under `components.embedding_diagnostic`:

```json
{ "code": "embedding_auth_failed", "provider": "gemini", "http_status": 401 }
```

| `code` | Meaning |
|---|---|
| `embedding_auth_failed` | The provider rejected the API key |
| `embedding_unavailable` | The provider was unreachable, timed out, or refused the request (model, quota, base URL) |

`http_status` is omitted if the provider never answered. The same `code` appears in `notices`
alongside `semantic_search_disabled`. The diagnostic never contains the API key or the provider's raw
response body.

### Refusing the fallback

Where an FTS fallback is undesirable, typically in production server deployments, set
`ESCUREL_EMBEDDER_REQUIRED=1` so the server refuses to boot if semantic embeddings are unavailable.

---

## 3. DuckDB 2.0.1 + DuckIR Vector Index

Escurel replaced DuckDB's legacy experimental `vss` HNSW extension with **DuckIR** (`DUCKIR_VSS`) on
**DuckDB 2.0.1**:

- **Transactional persistence:** Survives delete+insert page updates and clean/unclean restarts
  without index corruption or forced boot-time re-embeds.
- **Predicate pushdown:** Respects tenant, skill, and ACL filters natively.
- **Offline-safe loading:** Pre-installed DuckIR extensions load offline without attempting network
  fetches during startup.
- **Configuration:** `ESCUREL_INDEX_VECTOR=duckir` (default) or `none`. The legacy
  `ESCUREL_INDEX_HNSW` knob is deprecated and logs a boot warning if set.

---

## 4. Re-Embed Cost Guard When Switching Models

Switching embedding providers or models requires re-embedding existing blocks in the corpus. To
prevent accidental API bills on large knowledge bases:

- Local mode compares the configured provider/model against the workspace's stored index metadata.
- If the change would re-embed more blocks than `reembed_confirm_threshold` (configured in
  `config.toml`), `escurel up` pauses and explains the exact block count to re-embed.
- When you're ready to proceed, run:
  ```sh
  escurel up --confirm-reembed
  ```
