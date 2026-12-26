import type { ReportModel } from './report';
import type { WriteBackStatus } from './writeBack';
import type { RowSource } from './rowSource';
import type { PageAugmentView } from './augment';
// The host ↔ webview contract (SPEC §5): typed postMessage both ways.
// Shared by both tsconfigs, so nothing here may import `vscode` or Node.

import type { PreviewModel } from './preview';

export interface FieldView {
  name: string;
  label: string;
  /** `string | int | float | bool | date | datetime | enum | link` (or what the skill declared). */
  kind: string;
  /** `text | markdown | date | datetime | money | link | badge` — from `fields[].render`, else derived from `kind`. */
  render: string;
  required: boolean;
  value: unknown;
  /** The value as the form shows it. */
  display: string;
  values?: string[];
  /**
   * The `[[skill::id]]` references this value holds, in order. YAML parses a
   * bare `[[skill::id]]` into the nested list `[["skill::id"]]`, and a field
   * may hold several, so this is always a list. Opened through `resolve`,
   * never a guessed page id.
   */
  links?: { skill: string; id: string; wikilink: string }[];
}

export interface ActionView {
  /** The skill the action starts (`actions[].event`). */
  skill: string;
  /** The skill author's own label for the action (`actions[].label`). */
  label: string;
}

/** Where a page came from (SPEC §3.4): the thread and the run that last finished against it. */
export interface ThreadStrip {
  rootEventId: string;
  runId: string;
  /**
   * `processed | failed | dead_letter | cancelled | planned`, as the run finished. Absent when the
   * strip comes from a promoted draft's review rows, which do not say how the run ended.
   */
  runStatus?: string;
}

export interface PageModel {
  pageId: string;
  /** Stored bytes displayed by this page view. Used for revision-bound actions. */
  contentSha256?: string;
  title: string;
  skill: {
    id: string;
    description: string;
    summary?: string;
    autonomy: 'auto' | 'review' | 'confirm';
    layer: string;
    readOnly: boolean;
    backend: string;
    /** The skill's own OKF provenance in short phrases (verified, generated, stale after …). */
    facts?: string[];
    /** The skill has outlived its `stale_after`: shown as a word, not only a colour. */
    stale?: true;
  };
  fields: FieldView[];
  /** What the source system holds for a non-markdown page (read-only); absent for markdown. */
  preview?: PreviewModel;
  /** The skill's OKF `resource:` link, shown with the preview. */
  resource?: string;
  summary?: string;
  body: string;
  lastWrittenBy?: string | null;
  /** The form itself is read-only; editing happens in the Markdown view, held as a personal draft. */
  editable: boolean;
  actions: ActionView[];
  /** Absent when no run has finished against this page. */
  thread?: ThreadStrip;
  /** The report skill that draws this skill's records (its `viewer:`), if it names one. */
  viewer?: { report: string };
  /** The figures that report draws for THIS record (KPI and tables), when it can be shown. */
  report?: ReportModel;
  /** Present when the page is a ROW of an `instances: rows` skill: read-only source data plus notes. */
  source?: RowSource;
  /** The last write-back to the source, from the page's `escurel:write-back` events. */
  writeBack?: WriteBackStatus;
  /** What companion extensions add to this page view (sections, buttons, forms); absent when none. */
  augment?: PageAugmentView;
  /** The skill declares `chat: {page_bound: true}`: the page offers "Ask about this record". */
  chat?: true;
  /**
   * Charts the host fetched and checked for this body, by `<comparison>/<chart>`. The body only names
   * them; a name with no entry here is shown as its description.
   */
  charts?: Record<string, { src: string; alt: string }>;
  /** Server-rendered `anofox-visualization` blocks embedded in `body`. */
  renderedViz?: {
    index: number;
    label: string;
    caption?: string;
    kind: string;
    src?: string;
    error?: string;
  }[];
}

export type HostToWebview =
  | { type: 'loading' }
  | { type: 'page'; model: PageModel }
  | { type: 'error'; message: string }
  /** What became of a form the person submitted (`augment-form`). */
  | { type: 'augment-result'; id: string; ok: boolean; message: string };

export type StartMode = 'background' | 'plan' | 'terminal';

/**
 * What can be done to a run from where it is shown (run detail, the thread inspector, the Runner
 * view). `approve` and `fix-skill` are not run-control events: approving starts the skill again
 * with the plan, and fixing opens the skill. They sit here so every surface renders one list.
 */
export type RunControlAction = 'cancel' | 'retry' | 'requeue' | 'approve' | 'fix-skill';

export interface RunControl {
  action: RunControlAction;
  label: string;
  /** Deactivated, not hidden: a control that is not yours still shows, with the reason. */
  enabled: boolean;
  disabledReason?: string;
  /** What the control does, in one sentence (the tooltip): "Starts a new run; this attempt stays in history." */
  hint?: string;
}

export type WebviewToHost =
  | { type: 'ready' }
  | { type: 'open-page'; pageId: string }
  | { type: 'open-wikilink'; wikilink: string }
  | { type: 'view-skill'; skill: string }
  | { type: 'show-raw' }
  /** "Runs for this record": the host opens the Runs view filtered to THIS page. */
  | { type: 'show-runs' }
  /** "Ask about this record": the host opens THIS page's chat (its own page id, never a webview's). */
  | { type: 'ask-about-record' }
  | { type: 'propose-write-back'; field: string }
  | { type: 'open-original' }
  | { type: 'refresh' }
  | { type: 'open-thread'; rootEventId: string }
  | { type: 'open-run'; runId: string }
  | { type: 'start-skill'; skill: string; mode: StartMode }
  /** A button or list line a companion added: only the handle the host handed out travels. */
  | { type: 'augment-action'; id: string }
  /** A companion's form; the host validates the values again and can only create a draft. */
  | { type: 'augment-form'; id: string; values: Record<string, unknown> };

// ── the thread and run webviews (SPEC §3.5, §3.6) ────────────────────
//
// Three types, deliberately separate, because they are built by different hands
// against this file as the only contract:
//
//   ThreadView    what the lineage MEANS: a tree of cards with labels, chips and
//                 what a click opens. Produced from `list_lineage`.
//   ThreadLayout  where it all GOES: columns, positions, wire paths. Produced
//                 from a ThreadView, and the canvas draws exactly this.
//   FocusGraph    how a keyboard MOVES through it. Pure, so every rule is a unit
//                 test rather than a DOM experiment.

/** The colour roles SPEC §2 fixes per node kind; never a hex value. */
export type NodeTone = 'skill' | 'instance' | 'event' | 'run' | 'failed' | 'neutral';

export interface ThreadChip {
  text: string;
  tone: NodeTone;
}

/** What clicking a node opens (SPEC §3.5: "Nodes are clickable"). */
export type NodeTarget =
  | { open: 'thread'; rootEventId: string }
  | { open: 'run'; runId: string }
  | { open: 'review'; draftId?: string; changesetId?: string }
  | { open: 'page'; pageId: string }
  | { open: 'nothing' };

export type ThreadNodeKind = 'event' | 'run' | 'changeset' | 'draft';

export interface ThreadNode {
  id: string;
  kind: ThreadNodeKind;
  /** `null` for the root. Nodes whose parent was pruned by ACL hang off the root. */
  parent: string | null;
  children: string[];
  /** The gateway's `state`, verbatim: `inbox`/`processed`, `running`/`processed`/… */
  state: string | null;
  tone: NodeTone;
  title: string;
  subtitle?: string;
  /** Up to four meta lines, as the mock's cards carry. */
  meta: string[];
  chips: ThreadChip[];
  target: NodeTarget;
  /**
   * Present on a changeset or draft that a human can still decide, which is what
   * puts Promote and Discard on the card itself (SPEC §3.5 "Inline gate buttons").
   */
  gate?: { drafts: number; changesetId?: string; draftId?: string; disabledReason?: string };
  /**
   * How much room the card earns. `compact` is a node that is finished with nothing left to do (a
   * processed event or run, a decided changeset or page); `needs-you` waits on a person (see
   * `needsYou`) and gets the strongest card; everything else is `normal`. Absent means `normal`.
   */
  emphasis?: 'compact' | 'normal' | 'needs-you';
  /** Present when the node waits on a person, and why. */
  needsYou?: { reason: 'review' | 'approve-plan' | 'failed' | 'ask-human'; text: string };
  /** An open or decided changeset: who proposed it, when, and the pages it changes. */
  changeset?: { author?: string; at?: string; drafts: { id: string; title: string }[] };
  /** The skill this node is about: the skill an event was filed under, a run executed, a page belongs to. */
  skill?: string;
  /** The instance page this node is about (an event's page, a run's target, a draft's target). */
  pageId?: string;
  /** The run behind this node: a run's own id, or the run that wrote a changeset or draft. */
  runId?: string;
  /** Collapsed subtrees render as the mock's "… collapsed. Click to expand." row. */
  collapsible: boolean;
}

/** What a link on a node opens. The host decides the target from its OWN view of the node. */
export type NodeLinkKind = 'skill' | 'page' | 'run' | 'thread' | 'review';
export const NODE_LINK_KINDS: readonly NodeLinkKind[] = [
  'skill',
  'page',
  'run',
  'thread',
  'review',
];

export interface NodeLink {
  id: NodeLinkKind;
  /** In a person's words, never an id: 'View skill: customer-order', 'Open page: order-4500131'. */
  label: string;
}

export interface ThreadView {
  rootEventId: string;
  /** Flat and keyed by `id`; `parent`/`children` carry the tree. */
  nodes: ThreadNode[];
  /** Column headers, left to right, as the mock labels them. */
  columns: string[];
  /** `true` while more pages of the lineage are still being merged in. */
  loadingMore: boolean;
}

export interface LaidOutNode {
  id: string;
  column: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Hidden because an ancestor is collapsed; kept so focus order stays stable. */
  hidden: boolean;
}

export interface Wire {
  from: string;
  to: string;
  /** An SVG path in layout coordinates. */
  path: string;
  /** Dashed in the mock: a promoted draft, a sent notice. */
  style: 'solid' | 'promoted' | 'sent';
}

export interface ThreadLayout {
  nodes: LaidOutNode[];
  wires: Wire[];
  /** The whole graph's extent, for Fit. */
  bounds: { width: number; height: number };
  columnHeaders: { label: string; x: number }[];
  /**
   * One lane per cascade branch, top to bottom: the main chain first. A lane is only reported when
   * it has a visible card, so a collapsed branch leaves no empty band.
   */
  lanes: Lane[];
}

export interface Lane {
  index: number;
  y: number;
  height: number;
  /** What started the branch (the first lane is the main chain and has none). */
  title?: string;
}

/**
 * Keyboard movement, one entry per node: `→` follows a wire onward, `←` goes back
 * to the parent, `↑↓` move within a column. A collapsed node's hidden children
 * are absent, so focus never lands somewhere invisible.
 */
export interface FocusStep {
  next?: string;
  back?: string;
  up?: string;
  down?: string;
}

export interface FocusGraph {
  /** Where focus starts, and where `Fit` centres. */
  first: string;
  steps: Record<string, FocusStep>;
}

/** A row of the node inspector. `tone` colours the value, from tokens only. */
export interface InspectorRow {
  k: string;
  v: string;
  tone?: 'ok' | 'warn' | 'error';
  /** An identifier or setting only an engineer needs (trace id, harness...): shown under 'Technical details'. */
  tech?: boolean;
}

/**
 * What the node inspector shows for one node (the mock's detail panel): a key/value
 * table, an optional body, and a side table whose title varies by node kind.
 *
 * Built ONLY from what the gateway returned for that node. The mock shows things no tool
 * exposes — per-run token counts, what a run read and wrote — and an inspector that
 * invented them would be showing a design, not the thread. A row with no data is absent.
 */
/**
 * What a node offers, beyond reading it (M4). The host decides; the webview only renders and
 * posts back. An instance offers its skill's `actions` as Skill split buttons; a run offers
 * its controls; either may be absent.
 */
export interface InspectorActions {
  /** An instance node: the same Skill split buttons page-as-UI shows. */
  skills?: { pageId: string; actions: ActionView[] };
  /** A run node: Cancel / Retry / Requeue / Approve plan / Fix skill, as the run's state allows. */
  controls?: RunControl[];
  /** The skill that produced a run, for Fix skill. */
  skill?: string;
}

export interface InspectorView {
  title: string;
  /** What kind of node this is, in a person's words ('Agent run', 'Proposed changes'...). */
  kindLabel?: string;
  /** One sentence: what happened and what (if anything) waits for the person. */
  summary?: string;
  /** The node waits for a person: the panel makes it stand out. */
  needsYou?: boolean;
  actions?: InspectorActions;
  rows: InspectorRow[];
  bodyTitle?: string;
  body?: string;
  sideTitle: string;
  side: InspectorRow[];
  /** Where this node leads: its skill, its page, its run, its thread, its review. */
  links?: NodeLink[];
}

export type ThreadHostToWebview =
  | { type: 'thread-loading'; rootEventId: string }
  | {
      type: 'thread';
      view: ThreadView;
      layout: ThreadLayout;
      focus: FocusGraph;
    }
  | { type: 'thread-error'; message: string; canReconnect: boolean }
  /** The outline selected a node: the canvas highlights it and pans to it. */
  | { type: 'thread-select'; nodeId: string };

export type ThreadWebviewToHost =
  | { type: 'ready' }
  | { type: 'open-wikilink'; wikilink: string }
  | { type: 'open-node'; nodeId: string }
  | { type: 'select-node'; nodeId: string }
  | { type: 'promote'; changesetId?: string; draftId?: string }
  | { type: 'discard'; changesetId?: string; draftId?: string }
  | { type: 'start-skill'; skill: string; pageId: string; mode: StartMode }
  | { type: 'view-skill'; skill: string }
  /** A link on a node: only the kind travels; the host looks the target up in its own thread. */
  | { type: 'open-link'; nodeId: string; link: NodeLinkKind }
  /** `runId` for cancel/retry/approve/fix-skill; `eventId` for requeue. Checked against the thread. */
  | { type: 'run-control'; action: RunControlAction; runId?: string; eventId?: string }
  | { type: 'toggle-collapse'; nodeId: string }
  /** The toolbar's "Expand all": the host owns which nodes are collapsed. */
  | { type: 'expand-all' }
  | { type: 'refresh' };

// ── details view (the bottom panel) ──────────────────────────────────

/** The inspector actions a details view may send; everything else a thread offers stays on the canvas. */
export type DetailsAction = Extract<
  ThreadWebviewToHost,
  { type: 'start-skill' | 'view-skill' | 'run-control' | 'open-link' | 'open-wikilink' }
>;

/** What the details view shows: one node of one open thread. */
export interface ShownDetails {
  rootEventId: string;
  nodeId: string;
  detail: InspectorView;
}

export type DetailsHostToWebview =
  /** The node to show, with the thread it belongs to (every action goes back WITH this id). */
  | ({ type: 'details' } & ShownDetails)
  /** Nothing selected, or the thread closed. */
  | { type: 'details-empty' };

export type DetailsWebviewToHost =
  | { type: 'ready' }
  | { type: 'explain-view' }
  /** An inspector button, wrapped with the thread it was shown for. The host re-validates it. */
  | { type: 'details-action'; rootEventId: string; message: DetailsAction }
  /** Esc in the details view: give the focus back to that thread's canvas. */
  | { type: 'focus-canvas'; rootEventId: string };

// ── run detail ───────────────────────────────────────────────────────

export interface RunAttempt {
  n: number;
  startedAt?: string;
  endedAt?: string;
  /** `ok | converged | failed | timeout`, from `run-attempt`. */
  outcome: string;
  error?: string;
}

/** A `report_progress` step. `blocked` is the one that needs a human. */
export interface PlanStep {
  step: string;
  status: 'pending' | 'in_progress' | 'completed' | 'blocked';
}

export interface RunOutput {
  branch?: string;
  basePageId?: string;
  currentUnavailable?: boolean;
  disposition: 'committed' | 'proposed' | 'discarded' | 'unconfirmed';
  pageId?: string;
  version?: string;
  draftId?: string;
}

export interface ToolCallRow {
  output?: RunOutput;
  seq: number;
  tool: string;
  status: 'ok' | 'error' | 'rejected' | string;
  errorCode?: string | null;
  durationMs: number;
  bytes: { request: number; response: number };
  at: string;
  /** What the call asked, summarised and redacted by the gateway (absent when not kept). */
  argsSummary?: string;
  /** What came back, or why it failed, summarised and redacted by the gateway. */
  resultSummary?: string;
}

/** What a run cost, from `run-finished.usage` (summed over its attempts). */
export interface RunUsage {
  inputTokens: number;
  outputTokens: number;
  /** Absent when the harness reported tokens but no price. */
  costUsd?: number;
  model?: string;
}

/** A message a person sent the live run (`run-inject`, `run:<id>:inject:<n>`). */
export interface RunInjection {
  n: number;
  text: string;
  requestedBy?: string;
  at?: string;
}

export type TranscriptKind =
  | 'tool_call'
  | 'tool_result'
  | 'message'
  | 'error'
  | 'command'
  | 'thinking'
  | 'progress'
  | 'system'
  | 'result'
  | 'stderr';

/** One row of a run transcript, cleaned by the host (src/runs/transcript.ts or shared/transcript.ts). */
export interface TranscriptRecord {
  /** Position in the replay, from 0. */
  i: number;
  kind: TranscriptKind;
  attempt: number;
  name?: string;
  /** `sha256:` of the call's arguments: the arguments themselves are never stored. */
  digest?: string;
  summary: string;
  /** Optional full scrubbed multi-line text (e.g. when backend entry exceeds 200-char `summary`). */
  text?: string;
  /** Optional structured detail payload (e.g. formatted JSON args/output or extended text). */
  detail?: string;
  /** Original RFC 3339 timestamp when present. */
  ts?: string;
  /** Original raw JSONL line when parsed from a transcript blob. */
  rawLine?: string;
  /** Milliseconds after the first record; absent when the record has no readable time. */
  offsetMs?: number;
}

/** What the Transcript tab shows. Only `ready` has rows; every other state is said in words. */
export type TranscriptState =
  | { status: 'loading' }
  | { status: 'ready'; records: TranscriptRecord[]; raw?: string; bytes?: number }
  | {
      status: 'pending' | 'absent' | 'expired' | 'not-found' | 'error';
      message: string;
    };

export interface SkillRevisionView {
  hashKind?: 'stored_markdown' | 'effective_skill';
  pageId: string;
  version?: string;
  sha256: string;
}

export interface RunView {
  skillImprovement?: { available: true } | { available: false; reason: string };
  /** Metadata only; the captured instructions remain in the runner's protected ledger. */
  skillRevision?: SkillRevisionView;
  skillChanged?: boolean;
  skillRevisionUnavailable?: string;

  runId: string;
  /** `running | processed | failed | dead_letter | cancelled | planned`. */
  status: string;
  tone: NodeTone;
  harness?: string;
  model?: string;
  thinking?: string;
  runnerId?: string;
  runnerDisplayName?: string;
  autonomy?: string;
  targetPageId?: string;
  /** Copyable, per SPEC §3.6. */
  traceId?: string;
  /** The page or draft the run produced (`run-finished.produced_instance`). */
  producedPageId?: string;
  startedAt?: string;
  finishedAt?: string;
  depth?: number;
  attempts: RunAttempt[];
  maxAttempts?: number;
  plan: PlanStep[];
  planNote?: string;
  summary?: string;
  /** Why a failed run failed, in full: the reason the runner gave, else the last attempt's error. */
  failure?: string;
  /**
   * The run's own count, from `run-finished`. Not the same thing as `calls.length`:
   * per-call rows are attributed by the run-bound token, so a run can honestly
   * report four calls and expose none.
   */
  toolCallCount?: number;
  calls: ToolCallRow[];
  /** `null` when the last page has been read; pass back as `after`. */
  nextAfter: number | null;
  /** What can be done to this run now. Filled by the host (it knows whether the caller is an admin). */
  controls?: RunControl[];
  /** The skill the run executes, for Fix skill and for approving a plan. */
  skill?: string;
  usage?: RunUsage;
  /** The stored transcript's size (`run-finished.transcript`); absent when none was stored. */
  transcript?: { records: number; bytes: number };
  /** Messages people sent this run while it was live, in order. */
  injections: RunInjection[];
  /** Filled by the host: whether a message can be sent to this run now (see src/runs/steer.ts). */
  steer?: { available: true; hint?: string } | { available: false; reason: string };
  /**
   * A live run: the runtime holding its trigger event's claim lease (#818); absent when none does.
   * `runtime` is absent when the caller may not see which runtime it is (a member).
   */
  heldBy?: {
    runtime?: string;
    pageId?: string;
    until: string;
    harnesses?: { name: string; supports_inject?: boolean | null }[];
  };
}

export type RunHostToWebview =
  | { type: 'run-loading'; runId: string }
  | { type: 'run'; view: RunView }
  | { type: 'run-error'; message: string; canReconnect: boolean }
  | { type: 'run-transcript'; state: TranscriptState }
  /** The runner's answer to a steer, in words; `sent` clears the box. */
  | { type: 'steer-result'; sent: boolean; message: string };

export type RunWebviewToHost =
  | { type: 'propose-skill-improvement' }

  | { type: 'open-output'; seq: number }
  | { type: 'ready' }
  | { type: 'load-more-calls'; after: number }
  | { type: 'open-page'; pageId: string }
  | { type: 'open-thread'; rootEventId: string }
  | { type: 'copy-trace-id'; traceId: string }
  /** The host copies THIS panel's own run id; the webview names nothing. */
  | { type: 'copy-run-id' }
  /** The host opens THIS run's produced page; the webview names nothing. */
  | { type: 'open-produced' }
  | { type: 'run-control'; action: RunControlAction; runId: string; eventId?: string }
  | { type: 'view-skill'; skill: string }
  /** The Transcript tab was opened (or asks again): the host reads THIS panel's run. */
  | { type: 'load-transcript' }
  /** A message for THIS panel's live run; the host checks the run and the text again. */
  | { type: 'steer'; text: string }
  | { type: 'refresh' };

// ── overview board ───────────────────────────────────────────────────

/** How a line reads: needs a person, went well, or is just information. Never colour alone: the tile says it in words. */
export type OverviewTone = 'attention' | 'ok' | 'neutral';

/**
 * One line of a tile. It names no page, run or command: `key` is only a handle the host handed out and
 * can resolve against what it last sent, so a forged message opens nothing it did not offer.
 */
export interface OverviewItem {
  key: string;
  label: string;
  detail?: string;
  tone: OverviewTone;
}

export interface OverviewTile {
  id:
    | 'decisions'
    | 'agents'
    | 'attention'
    | 'open'
    | 'recent'
    | `declared:${string}`
    | `ext:${string}`;
  title: string;
  /** The answer in a sentence: "3 waiting for you", "All clear". */
  headline: string;
  tone: OverviewTone;
  items: OverviewItem[];
  /** How many more there are than the items show. */
  more?: number;
  /** What to say when there are no items. */
  empty: string;
}

export interface OverviewView {
  tiles: OverviewTile[];
  /** Whether the calm focus view is on (the board offers the way out, or in). */
  focusOn: boolean;
  /** When the board was read, as the host's clock saw it. */
  updatedAt: string;
}

export type OverviewHostToWebview =
  | { type: 'overview-loading' }
  | { type: 'overview'; view: OverviewView }
  | { type: 'overview-error'; message: string };

export type OverviewWebviewToHost =
  | { type: 'ready' }
  | { type: 'refresh' }
  | { type: 'open'; key: string }
  /** The view a tile belongs to (Awaiting, Runs, Knowledge): the host maps the tile id, nothing is named. */
  | { type: 'open-tile'; tile: OverviewTile['id'] }
  | { type: 'toggle-focus' };

// ── review preview (what companion hooks add beside a review diff) ──

export type ReviewPreviewHostToWebview = { type: 'review-preview'; view: PageAugmentView };

export type ReviewPreviewWebviewToHost =
  | { type: 'ready' }
  /** A list line a companion added: only the handle the host handed out travels. */
  | { type: 'augment-action'; id: string };

// ── chat (SPEC §3.11) ─────────────────────────────────────────────────

export type ChatAnswerStatus = 'ok' | 'failed' | 'cancelled';

/** One row of the conversation, cleaned by the host (src/chat/chatModel.ts). */
export type ChatRow =
  | { kind: 'user'; key: string; text: string; ts: string }
  | {
      kind: 'assistant';
      key: string;
      text: string;
      ts: string;
      status: ChatAnswerStatus;
      /** The run that answered: "Show how I got this" sends this row's key back. */
      runId?: string | undefined;
      drafts: string[];
    }
  | { kind: 'pending'; key: string; text: string }
  | { kind: 'notice'; key: string; text: string };

/** A conversation in Recent. `key` is opaque: the host maps it back to the page it offered. */
export interface ChatConversationItem {
  key: string;
  title: string;
  when: string;
}

export interface ChatViewState {
  /** `signed-out`: no verified identity, so no private chat. `unavailable`: the chat skills are not installed. */
  status: 'ready' | 'signed-out' | 'unavailable' | 'error';
  /** One line for a non-ready status. */
  message?: string;
  recent: ChatConversationItem[];
  /** The open conversation, or none for a new chat. */
  current?: { key: string; title: string } | undefined;
  rows: ChatRow[];
  /** Pages pinned as context for the next question (at most 10), by opaque key. */
  focus: { key: string; title: string }[];
  /** False while a question is being sent. */
  canSend: boolean;
}

export type ChatHostToWebview = { type: 'chat-state'; state: ChatViewState };

export type ChatWebviewToHost =
  | { type: 'ready' }
  | { type: 'new-chat' }
  | { type: 'open-conversation'; key: string }
  | { type: 'send'; text: string }
  /** A `[[skill::id]]` in an answer; the host opens it only if an answer on show cites it. */
  | { type: 'open-wikilink'; wikilink: string }
  /** "Show how I got this" on the assistant row with this key. */
  | { type: 'show-run'; key: string }
  /** "Review" on the `index`-th draft of the assistant row with this key. */
  | { type: 'review-draft'; key: string; index: number }
  /** Unpin a focus chip. */
  | { type: 'remove-focus'; key: string };
