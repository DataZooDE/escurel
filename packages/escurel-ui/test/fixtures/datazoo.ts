import type {
  Draft,
  ExpandResponse,
  Instance,
  SearchHit,
  Skill,
  WikilinkParsed,
} from '../../src/shared/types';
import type { NeighbourEdge, WhoAmI } from '../../src/transport/types';

export const DATAZOO_WHOAMI: WhoAmI = {
  subject: 'joachim@datazoo.de',
  role: 'admin',
  workspace: 'personal',
  capabilities: {
    drafts: true,
    write: true,
  },
};

export const DATAZOO_TOOLS: string[] = [
  'whoami',
  'list_skills',
  'list_instances',
  'expand',
  'search',
  'resolve',
  'neighbours',
  'update_page',
  'delete_page',
  'list_drafts',
  'get_draft',
  'promote_draft',
  'discard_draft',
  'list_inbox',
  'capture_event',
  'assign_event',
];

export const DATAZOO_SKILLS: Skill[] = [
  {
    id: 'vendor',
    title: 'Supplier Risk & Vendor SLA',
    description: 'Active suppliers, SLA uptime, risk tiers, and renewal obligations.',
    summary: 'Tracks vendor delivery reliability and contractual SLA exposure.',
    required_frontmatter: ['title', 'risk_tier'],
    optional_frontmatter: ['sla_target', 'renewal_date', 'owner'],
    is_event_typed: false,
    visibility: 'public',
    owner_field: 'owner',
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: true },
    layer: 'overlay',
    autonomy: 'review',
    folder: 'procurement',
    role: 'record',
    fields: [
      { name: 'title', kind: 'string', required: true, label: 'Vendor' },
      {
        name: 'risk_tier',
        kind: 'enum',
        required: true,
        values: ['low', 'medium', 'high'],
        label: 'Risk Tier',
        render: 'badge',
      },
      { name: 'sla_target', kind: 'string', required: false, label: 'SLA Target' },
      { name: 'owner', kind: 'string', required: false, label: 'Owner' },
    ],
  },
  {
    id: 'sop-plan',
    title: 'S&OP Forecasting',
    description: 'Sales & Operations demand plans linked to Anofox time-series forecasts.',
    summary: 'Monthly demand consensus and forecast error tracking.',
    required_frontmatter: ['title', 'horizon'],
    optional_frontmatter: ['mape', 'primary_supplier'],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: true },
    layer: 'overlay',
    autonomy: 'review',
    folder: 'planning',
    role: 'record',
    fields: [
      { name: 'title', kind: 'string', required: true, label: 'Plan Name' },
      { name: 'horizon', kind: 'string', required: true, label: 'Horizon' },
      { name: 'mape', kind: 'string', required: false, label: 'MAPE' },
    ],
  },
  {
    id: 'account',
    title: 'CRM Accounts',
    description: 'Enterprise customer accounts, ARR, and expansion signals.',
    summary: 'Key customer profiles tied to S&OP commitments.',
    required_frontmatter: ['title', 'stage'],
    optional_frontmatter: ['arr_eur', 'owner'],
    is_event_typed: false,
    visibility: 'public',
    owner_field: 'owner',
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'auto',
    folder: 'sales',
    role: 'record',
  },
  {
    id: 'workshop',
    title: 'Workshop Notes',
    description: 'Facilitated discovery and architecture workshops with stakeholders.',
    summary: 'Decisions, open risks, and follow-up actions from live sessions.',
    required_frontmatter: ['title', 'date'],
    optional_frontmatter: ['participants'],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'review',
    folder: 'notes',
    role: 'record',
  },
  {
    id: 'document',
    title: 'PDF Ingestion',
    description: 'Chunked contracts, SLA appendices, and technical briefs ingested from PDF.',
    summary: 'Read-only source chunks linked from analytical records.',
    required_frontmatter: ['title'],
    optional_frontmatter: ['source_pdf'],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'document' },
    capabilities: { writable: false, granularity: 'block', search: 'hybrid', supports_crdt: false },
    layer: 'base@core@1.0',
    autonomy: 'review',
    folder: 'sources',
    role: 'record',
  },
];

export const DATAZOO_INSTANCES: Record<string, Instance[]> = {
  vendor: [
    {
      page_id: 'instances/vendor/nordic-freight',
      skill: 'vendor',
      frontmatter: {
        title: 'Nordic Freight AG',
        risk_tier: 'high',
        sla_target: '99.2%',
        owner: 'anna.weber',
      },
      at: '2026-12-18T10:15:00Z',
    },
    {
      page_id: 'instances/vendor/rhine-packaging',
      skill: 'vendor',
      frontmatter: {
        title: 'Rhine Packaging GmbH',
        risk_tier: 'low',
        sla_target: '99.8%',
        owner: 'markus.klein',
      },
      at: '2026-12-17T08:30:00Z',
    },
  ],
  'sop-plan': [
    {
      page_id: 'instances/sop-plan/q1-2027-emea',
      skill: 'sop-plan',
      frontmatter: {
        title: 'Q1 2027 EMEA Demand Plan',
        horizon: '12w',
        mape: '6.4%',
        primary_supplier: '[[vendor::nordic-freight]]',
      },
      at: '2026-12-19T14:20:00Z',
    },
  ],
  account: [
    {
      page_id: 'instances/account/bavaria-medtech',
      skill: 'account',
      frontmatter: {
        title: 'Bavaria MedTech',
        stage: 'expansion',
        arr_eur: 185000,
        owner: 'lukas.meyer',
      },
      at: '2026-12-16T11:00:00Z',
    },
  ],
  workshop: [
    {
      page_id: 'instances/workshop/anofox-kickoff',
      skill: 'workshop',
      frontmatter: {
        title: 'Anofox S&OP Alignment Workshop',
        date: '2026-12-15',
        participants: 'Supply Chain, Finance, Data Platform',
      },
      at: '2026-12-15T16:00:00Z',
    },
  ],
  document: [
    {
      page_id: 'instances/document/nordic-freight-sla-2026',
      skill: 'document',
      frontmatter: {
        title: 'Nordic Freight SLA Appendix 2026.pdf',
        source_pdf: 'nordic-freight-sla-2026.pdf',
      },
      at: '2026-12-10T09:00:00Z',
    },
  ],
};

export const DATAZOO_PAGES: Record<string, ExpandResponse> = {
  'instances/vendor/nordic-freight': {
    page: {
      page_id: 'instances/vendor/nordic-freight',
      slug: 'nordic-freight',
      skill: 'vendor',
      page_kind: 'instance',
      last_written_by: 'agent:sla-monitor',
    },
    frontmatter: {
      title: 'Nordic Freight AG',
      risk_tier: 'high',
      sla_target: '99.2%',
      owner: 'anna.weber',
      renewal_date: '2027-03-01',
    },
    body: 'Port delays in Gothenburg pushed Q4 on-time delivery to **96.4%**, breaching the **99.2%** SLA target.\n\nCross-references:\n- [[sop-plan::q1-2027-emea]]\n- [[document::nordic-freight-sla-2026]]',
    blocks: [
      {
        anchor: 'summary',
        content: 'Q4 on-time delivery dropped to 96.4% (-2.8pp vs SLA).',
      },
    ],
    wikilinks_out: [
      { skill: 'sop-plan', id: 'q1-2027-emea', anchor: null, version: null, alias: null },
      { skill: 'document', id: 'nordic-freight-sla-2026', anchor: null, version: null, alias: null },
    ],
    content_sha256: 'sha256-nordic-v1',
    content:
      '---\ntitle: Nordic Freight AG\nrisk_tier: high\nsla_target: 99.2%\nowner: anna.weber\n---\n\nPort delays in Gothenburg pushed Q4 on-time delivery to **96.4%**, breaching the **99.2%** SLA target.\n\n- [[sop-plan::q1-2027-emea]]\n- [[document::nordic-freight-sla-2026]]\n',
  },
  'instances/sop-plan/q1-2027-emea': {
    page: {
      page_id: 'instances/sop-plan/q1-2027-emea',
      slug: 'q1-2027-emea',
      skill: 'sop-plan',
      page_kind: 'instance',
      last_written_by: 'joachim@datazoo.de',
    },
    frontmatter: {
      title: 'Q1 2027 EMEA Demand Plan',
      horizon: '12w',
      mape: '6.4%',
      primary_supplier: '[[vendor::nordic-freight]]',
    },
    body: 'Anofox ensemble forecast expects +11% seasonal uplift for [[account::bavaria-medtech]].\n\nPrimary transport dependency: [[vendor::nordic-freight]].',
    blocks: [],
    wikilinks_out: [
      { skill: 'account', id: 'bavaria-medtech', anchor: null, version: null, alias: null },
      { skill: 'vendor', id: 'nordic-freight', anchor: null, version: null, alias: null },
    ],
    content_sha256: 'sha256-sop-v2',
    content:
      '---\ntitle: Q1 2027 EMEA Demand Plan\nhorizon: 12w\nmape: 6.4%\n---\n\nAnofox ensemble forecast expects +11% seasonal uplift for [[account::bavaria-medtech]].\n\nPrimary transport dependency: [[vendor::nordic-freight]].\n',
  },
  'instances/account/bavaria-medtech': {
    page: {
      page_id: 'instances/account/bavaria-medtech',
      slug: 'bavaria-medtech',
      skill: 'account',
      page_kind: 'instance',
      last_written_by: 'lukas.meyer',
    },
    frontmatter: {
      title: 'Bavaria MedTech',
      stage: 'expansion',
      arr_eur: 185000,
      owner: 'lukas.meyer',
    },
    body: 'Expanding cold-chain telemetry rollout across 4 clinics. Discussed during [[workshop::anofox-kickoff]].',
    blocks: [],
    wikilinks_out: [
      { skill: 'workshop', id: 'anofox-kickoff', anchor: null, version: null, alias: null },
    ],
    content_sha256: 'sha256-bavaria-v1',
    content:
      '---\ntitle: Bavaria MedTech\nstage: expansion\narr_eur: 185000\nowner: lukas.meyer\n---\n\nExpanding cold-chain telemetry rollout across 4 clinics.\n',
  },
  'instances/workshop/anofox-kickoff': {
    page: {
      page_id: 'instances/workshop/anofox-kickoff',
      slug: 'anofox-kickoff',
      skill: 'workshop',
      page_kind: 'instance',
      last_written_by: 'joachim@datazoo.de',
    },
    frontmatter: {
      title: 'Anofox S&OP Alignment Workshop',
      date: '2026-12-15',
      participants: 'Supply Chain, Finance, Data Platform',
    },
    body: 'Aligned on weekly MAPE target (< 7%) and fallback carrier evaluation against [[vendor::rhine-packaging]].',
    blocks: [],
    wikilinks_out: [
      { skill: 'vendor', id: 'rhine-packaging', anchor: null, version: null, alias: null },
    ],
    content_sha256: 'sha256-workshop-v1',
    content:
      '---\ntitle: Anofox S&OP Alignment Workshop\ndate: 2026-12-15\n---\n\nAligned on weekly MAPE target (< 7%).\n',
  },
  'instances/document/nordic-freight-sla-2026': {
    page: {
      page_id: 'instances/document/nordic-freight-sla-2026',
      slug: 'nordic-freight-sla-2026',
      skill: 'document',
      page_kind: 'instance',
      last_written_by: 'pdf-ingester',
    },
    frontmatter: {
      title: 'Nordic Freight SLA Appendix 2026.pdf',
      source_pdf: 'nordic-freight-sla-2026.pdf',
    },
    body: 'Section 4.2: Service credits of 5% apply when quarterly on-time delivery falls below 99.0%.',
    blocks: [
      {
        anchor: 'chunk-1',
        content: 'Section 4.2: Service credits of 5% apply below 99.0% OTD.',
      },
    ],
    wikilinks_out: [],
    chunks_total: 12,
    chunks_truncated: true,
    content_sha256: 'sha256-doc-v1',
  },
  'skills/vendor': {
    page: {
      page_id: 'skills/vendor',
      slug: 'vendor',
      skill: 'vendor',
      page_kind: 'skill',
      last_written_by: 'joachim@datazoo.de',
    },
    frontmatter: {
      title: 'Supplier Risk & Vendor SLA',
      description: 'Active suppliers, SLA uptime, risk tiers, and renewal obligations.',
    },
    body: '# Supplier Risk & Vendor SLA\n\nTrack SLA compliance and escalate high-risk carriers before renewal.',
    blocks: [],
    wikilinks_out: [],
    content_sha256: 'sha256-skill-vendor-v1',
  },
};

export const DATAZOO_DRAFTS: Draft[] = [
  {
    draft_id: 'draft-nordic-sla-01',
    target_page_id: 'instances/vendor/nordic-freight',
    content:
      '---\ntitle: Nordic Freight AG\nrisk_tier: high\nsla_target: 99.2%\nowner: anna.weber\n---\n\nRecommend invoking Section 4.2 service credit (5%) citing [[document::nordic-freight-sla-2026]].\n',
    content_sha256: 'sha256-draft-01',
    base_sha256: 'sha256-nordic-v1',
    author: 'agent:sla-monitor',
    event_id: 'evt-1001',
    status: 'open',
    reason: 'Autonomy review required for vendor risk updates',
    decided_by: null,
    created_at: '2026-12-20T09:10:00Z',
    changeset_id: 'cs-1001',
    base_version: 'v1',
    run_id: 'run-sla-42',
    root_event_id: 'evt-1001',
  },
];

export const DATAZOO_SEARCH_HITS: SearchHit[] = [
  {
    page_id: 'instances/vendor/nordic-freight',
    slug: 'nordic-freight',
    skill: 'vendor',
    page_kind: 'instance',
    anchor: 'summary',
    snippet: 'Port delays in Gothenburg pushed Q4 on-time delivery to 96.4%, breaching SLA.',
    score: 0.96,
  },
  {
    page_id: 'instances/document/nordic-freight-sla-2026',
    slug: 'nordic-freight-sla-2026',
    skill: 'document',
    page_kind: 'instance',
    anchor: 'chunk-1',
    snippet: 'Service credits of 5% apply when quarterly on-time delivery falls below 99.0%.',
    score: 0.88,
  },
];

export const DATAZOO_NEIGHBOURS: Record<string, { inbound: NeighbourEdge[]; outbound: NeighbourEdge[] }> = {
  'instances/vendor/nordic-freight': {
    inbound: [
      {
        page_id: 'instances/sop-plan/q1-2027-emea',
        title: 'Q1 2027 EMEA Demand Plan',
        skill: 'sop-plan',
        direction: 'inbound',
        link_type: 'wikilink',
      },
    ],
    outbound: [
      {
        page_id: 'instances/sop-plan/q1-2027-emea',
        title: 'Q1 2027 EMEA Demand Plan',
        skill: 'sop-plan',
        direction: 'outbound',
        link_type: 'wikilink',
      },
      {
        page_id: 'instances/document/nordic-freight-sla-2026',
        title: 'Nordic Freight SLA Appendix 2026.pdf',
        skill: 'document',
        direction: 'outbound',
        link_type: 'wikilink',
      },
    ],
  },
  'instances/sop-plan/q1-2027-emea': {
    inbound: [
      {
        page_id: 'instances/vendor/nordic-freight',
        title: 'Nordic Freight AG',
        skill: 'vendor',
        direction: 'inbound',
        link_type: 'wikilink',
      },
    ],
    outbound: [
      {
        page_id: 'instances/account/bavaria-medtech',
        title: 'Bavaria MedTech',
        skill: 'account',
        direction: 'outbound',
        link_type: 'wikilink',
      },
      {
        page_id: 'instances/vendor/nordic-freight',
        title: 'Nordic Freight AG',
        skill: 'vendor',
        direction: 'outbound',
        link_type: 'wikilink',
      },
    ],
  },
};

export const DATAZOO_RESOLVE: Record<string, { parsed: WikilinkParsed; page_id: string | null }> = {
  '[[vendor::nordic-freight]]': {
    parsed: { skill: 'vendor', id: 'nordic-freight', anchor: null, version: null, alias: null },
    page_id: 'instances/vendor/nordic-freight',
  },
  '[[sop-plan::q1-2027-emea]]': {
    parsed: { skill: 'sop-plan', id: 'q1-2027-emea', anchor: null, version: null, alias: null },
    page_id: 'instances/sop-plan/q1-2027-emea',
  },
  '[[account::bavaria-medtech]]': {
    parsed: { skill: 'account', id: 'bavaria-medtech', anchor: null, version: null, alias: null },
    page_id: 'instances/account/bavaria-medtech',
  },
  '[[document::nordic-freight-sla-2026]]': {
    parsed: {
      skill: 'document',
      id: 'nordic-freight-sla-2026',
      anchor: null,
      version: null,
      alias: null,
    },
    page_id: 'instances/document/nordic-freight-sla-2026',
  },
  '[[workshop::anofox-kickoff]]': {
    parsed: { skill: 'workshop', id: 'anofox-kickoff', anchor: null, version: null, alias: null },
    page_id: 'instances/workshop/anofox-kickoff',
  },
  '[[vendor::rhine-packaging]]': {
    parsed: { skill: 'vendor', id: 'rhine-packaging', anchor: null, version: null, alias: null },
    page_id: 'instances/vendor/rhine-packaging',
  },
};

// ── Phase 2 realistic DataZoo / Anofox fixtures ──────────────────────────────

export const DATAZOO_TOOL_DESCRIPTORS = [
  {
    name: 'whoami',
    description: 'Verified caller identity, tenant, and admin flag.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_skills',
    description: 'List knowledge-base types (skills) and their fields.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/explorer.html' } },
  },
  {
    name: 'list_instances',
    description: 'List pages of a skill with optional cursor pagination or frontmatter filter.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/explorer.html' } },
  },
  {
    name: 'expand',
    description: 'Read frontmatter, body, blocks, and outbound wikilinks.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/page.html' } },
  },
  {
    name: 'update_page',
    description: 'Create or overwrite a markdown page with CAS protection.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/review.html' } },
  },
  {
    name: 'delete_page',
    description: 'Archive (soft-delete) a markdown page.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_runtimes',
    description: 'Registered runners joined with live heartbeat status.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'query_instance',
    description: 'Run a parameterized query over one sql_view instance.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_messages',
    description: 'Read governed chat messages for a chat group.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'append_message',
    description: 'Append a governed message to a chat group.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_events',
    description: 'List events and run lifecycle rows.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_inbox',
    description: 'List unassigned and pending inbox events with optional diagnostics.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/inbox.html' } },
  },
  {
    name: 'capture_event',
    description: 'Capture a user event, manual skill trigger, or run-control event.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'assign_event',
    description: 'Assign an inbox event to an instance page.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_lineage',
    description: 'Read the causal event/run/draft graph under a root event.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'get_run_tool_calls',
    description: 'Read ordered MCP calls made by a run.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'fetch_blob',
    description: 'Fetch a document original or finished run transcript.',
    scope: 'agent' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'usage_report',
    description: 'Admin: run counts, tokens, and cost grouped by skill/agent/page/model/day.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_credentials',
    description: 'Admin: registered SQL/storage credential names (never secrets).',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_endpoints',
    description: 'Admin: registered remote OpenAPI/MCP endpoints.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'validate_endpoints',
    description: 'Admin: probe registered remote endpoints.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'validate_bindings',
    description: 'Admin: check SQL view binding health and schema drift.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'list_packs',
    description: 'Admin: subscribed skill packs and content hashes.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
  {
    name: 'admin_webhook_deliveries',
    description: 'Admin: recent outbound webhook delivery outcomes.',
    scope: 'admin' as const,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    _meta: { escurel: { execution: 'deterministic' } },
  },
];

export const DATAZOO_TEAM_TOOLS: string[] = DATAZOO_TOOL_DESCRIPTORS.map((t) => t.name);

export const DATAZOO_SOLO_TOOLS: string[] = [
  'list_skills',
  'list_instances',
  'search',
  'resolve',
  'expand',
  'neighbours',
  'update_page',
  'delete_page',
  'ingest_upload',
  'provenance_ancestry',
];

export const DATAZOO_AGENTS: Instance[] = [
  {
    page_id: 'markdown/instances/escurel-agent/sla-monitor.md',
    skill: 'escurel-agent',
    at: '2026-12-01T09:00:00Z',
    frontmatter: {
      id: 'sla-monitor',
      kind: 'instance',
      skill: 'escurel-agent',
      harness: 'claude-code',
      model: 'claude-sonnet-4-5',
      skills: ['[[skill::vendor]]', '[[skill::sop-plan]]'],
      scopes: { tools: ['expand', 'neighbours', 'update_page'], write: ['markdown/instances/vendor/*'] },
      max_concurrent: 2,
    },
  },
  {
    page_id: 'markdown/instances/escurel-agent/sop-analyst.md',
    skill: 'escurel-agent',
    at: '2026-12-10T11:30:00Z',
    frontmatter: {
      id: 'sop-analyst',
      kind: 'instance',
      skill: 'escurel-agent',
      harness: 'codex',
      model: 'gpt-5',
      skills: ['[[skill::sop-plan]]'],
      max_concurrent: 1,
    },
  },
];

export const DATAZOO_AGENT_USAGE = {
  group_by: ['agent' as const],
  since: '2026-11-21T00:00:00Z',
  until: '2026-12-21T00:00:00Z',
  total: {
    runs: 48,
    by_status: { processed: 44, failed: 3, cancelled: 1 } as Record<string, number>,
    input_tokens: 184200,
    output_tokens: 52100,
    cost_usd: 4.82,
    unpriced_runs: 0,
  },
  rows: [
    {
      group: { agent: 'agent:sla-monitor' },
      runs: 34,
      by_status: { processed: 32, failed: 2 } as Record<string, number>,
      input_tokens: 129400,
      output_tokens: 36800,
      cost_usd: 3.41,
      unpriced_runs: 0,
    },
    {
      group: { agent: 'agent:sop-analyst' },
      runs: 14,
      by_status: { processed: 12, failed: 1, cancelled: 1 } as Record<string, number>,
      input_tokens: 54800,
      output_tokens: 15300,
      cost_usd: 1.41,
      unpriced_runs: 0,
    },
  ],
};

export const DATAZOO_RUNTIMES = [
  {
    runner_id: 'anofox-runner-eu1',
    page_id: 'markdown/instances/escurel-runtime/anofox-runner-eu1.md',
    status: 'online',
    last_seen: '2026-12-20T23:54:00Z',
    age_s: 12,
    stale_after_s: 90,
    version: '0.14.2',
    role: 'runner' as const,
    live_runs: 1,
    max_concurrent: 4,
    labels: ['eu-central', 'duckdb', 'anofox'],
    claim_holder: 'escurel-runner#eu1-a',
    harnesses: [
      { name: 'claude-code', version: '2.1.4', available: true, supports_inject: true },
      { name: 'codex', version: '0.42.0', available: true, supports_inject: false },
      { name: 'echo', version: '0.1.0', available: true, supports_inject: true },
    ],
  },
  {
    runner_id: 'anofox-runner-batch',
    page_id: 'markdown/instances/escurel-runtime/anofox-runner-batch.md',
    status: 'stale',
    last_seen: '2026-12-20T23:41:00Z',
    age_s: 792,
    stale_after_s: 90,
    version: '0.13.9',
    role: 'runner' as const,
    live_runs: 0,
    max_concurrent: 2,
    labels: ['batch', 'gpu'],
    claim_holder: null,
    harnesses: [
      { name: 'claude-code', available: false, probe_error: 'CLI binary missing on PATH' },
    ],
  },
];

export const DATAZOO_CREDENTIALS = [
  {
    name: 'duckdb-sop-prod',
    connector: 'duckdb',
    created_at: '2026-10-01T08:15:00Z',
    created_by: 'joachim@datazoo.de',
  },
  {
    name: 'sap-erp-ro',
    connector: 'postgres',
    created_at: '2026-10-12T14:30:00Z',
    created_by: 'ops@datazoo.de',
  },
];

export const DATAZOO_ENDPOINTS = [
  {
    name: 'anofox-forecast-api',
    kind: 'openapi',
    base_url: 'https://forecast.datazoo.internal/v2',
    auth_scheme: 'bearer',
    secret_kind: 'gsm',
    created_at: '2026-11-01T09:00:00Z',
    created_by: 'joachim@datazoo.de',
  },
  {
    name: 'sap-mm-mcp',
    kind: 'mcp',
    base_url: 'https://sap-mcp.datazoo.internal/mcp',
    auth_scheme: 'api_key',
    secret_kind: 'env',
    created_at: '2026-11-15T11:20:00Z',
    created_by: 'ops@datazoo.de',
  },
];

export const DATAZOO_ENDPOINT_PROBES = {
  ok: false,
  unreachable: 1,
  endpoints: [
    { name: 'anofox-forecast-api', kind: 'openapi', status: 'ok', detail: '200 OK in 42ms' },
    { name: 'sap-mm-mcp', kind: 'mcp', status: 'unreachable', detail: 'TCP timeout after 3000ms' },
  ],
};

export const DATAZOO_BINDING_PROBES = {
  ok: false,
  degraded: 1,
  bindings: [
    {
      page_id: 'markdown/instances/sql_view/sop-forecast.md',
      view: 'analytics.v_sop_forecast_q1',
      status: 'ok',
      detail: '6 columns verified',
    },
    {
      page_id: 'markdown/instances/sql_view/vendor-sla-history.md',
      view: 'analytics.v_vendor_sla_rollup',
      status: 'drift',
      detail: 'Missing column: breach_penalty_eur',
    },
  ],
};

export const DATAZOO_QUERY_INSTANCE_RESULT = {
  schema: [
    { name: 'sku', type: 'VARCHAR' },
    { name: 'supplier', type: 'VARCHAR' },
    { name: 'p50_demand', type: 'DOUBLE' },
    { name: 'mape_pct', type: 'DOUBLE' },
    { name: 'risk_tier', type: 'VARCHAR' },
  ],
  rows: [
    { sku: 'MED-1042', supplier: 'nordic-freight', p50_demand: 4200, mape_pct: 6.4, risk_tier: 'high' },
    { sku: 'PKG-3308', supplier: 'rhine-packaging', p50_demand: 11800, mape_pct: 3.1, risk_tier: 'low' },
    { sku: 'MED-2091', supplier: 'nordic-freight', p50_demand: 1950, mape_pct: 8.9, risk_tier: 'medium' },
  ],
  truncated: false,
};

export const DATAZOO_PACKS = [
  {
    pack_id: 'datazoo-supply-chain',
    version: '1.4.0',
    vertical: 'supply-chain',
    publisher: 'datazoo',
    content_hash: 'sha256:9f84b2c7d10e',
  },
  {
    pack_id: 'anofox-forecasting',
    version: '2.1.3',
    vertical: 'analytics',
    publisher: 'anofox',
    content_hash: 'sha256:41a7e8f02b99',
  },
];

export const DATAZOO_WEBHOOK_DELIVERIES = {
  configured: true,
  deliveries: [
    {
      event_id: 'evt:supplier-risk-audit-01',
      at_ms: 1797810840000,
      ok: true,
      http_status: 202,
      error: null,
    },
    {
      event_id: 'evt:sop-forecast-drift-02',
      at_ms: 1797810510000,
      ok: false,
      http_status: 503,
      error: 'runner queue saturated',
    },
  ],
};

export const DATAZOO_RUN_VIEW = {
  runId: 'supplier-risk-audit',
  skill: 'vendor',
  triggerEventId: 'evt:supplier-risk-audit-01',
  pageId: 'instances/vendor/nordic-freight',
  status: 'processed',
  startedAt: '2026-12-20T23:40:00Z',
  finishedAt: '2026-12-20T23:40:48Z',
  durationMs: 48_000,
  attempts: 1,
  usage: {
    input_tokens: 4120,
    output_tokens: 1380,
    cost_usd: 0.08,
    model: 'claude-sonnet-4-5',
  },
  steps: [
    { id: 's1', label: 'Load Nordic Freight SLA', status: 'completed' as const },
    { id: 's2', label: 'Query sop-forecast demand exposure', status: 'completed' as const },
    { id: 's3', label: 'Draft updated risk tier', status: 'completed' as const },
  ],
  calls: [
    {
      seq: 1,
      tool: 'expand',
      status: 'ok' as const,
      errorCode: null,
      durationMs: 42,
      requestBytes: 128,
      responseBytes: 2480,
      at: '2026-12-20T23:40:04Z',
      argsSummary: 'page_id=instances/vendor/nordic-freight',
      resultSummary: 'ok (2.4 KiB)',
    },
    {
      seq: 2,
      tool: 'query_instance',
      status: 'ok' as const,
      errorCode: null,
      durationMs: 118,
      requestBytes: 210,
      responseBytes: 1840,
      at: '2026-12-20T23:40:12Z',
      argsSummary: 'ref=sop-forecast',
      resultSummary: '3 rows returned',
    },
  ],
  nextAfter: null,
  coverage: 'partial' as const,
  controls: [],
  drafts: [],
  skillRevision: undefined,
};

export const DATAZOO_RUN_TRANSCRIPT = {
  status: 'ready' as const,
  records: [
    {
      index: 0,
      kind: 'tool_call' as const,
      atMs: 4000,
      offsetMs: 4000,
      summary: 'expand instances/vendor/nordic-freight',
      detail: '{"page_id":"instances/vendor/nordic-freight"}',
    },
    {
      index: 1,
      kind: 'tool_result' as const,
      atMs: 4042,
      offsetMs: 4042,
      summary: 'Loaded SLA target 99.5%, risk_tier=high',
      detail: '{"risk_tier":"high","sla_target":"99.5%"}',
    },
    {
      index: 2,
      kind: 'message' as const,
      atMs: 46000,
      offsetMs: 46000,
      summary: 'Proposed SLA renewal buffer due to Q1 demand surge.',
      detail: 'Proposed SLA renewal buffer due to Q1 demand surge.',
    },
  ],
  truncated: false,
  total: 3,
};

export const DATAZOO_INBOX_PAGE = {
  events: [
    {
      event_id: 'evt:gothenburg-sla-01',
      label_skill: 'vendor',
      title: 'Gothenburg SLA breach',
      status: 'inbox',
      at: '2026-12-21T07:55:00Z',
      root_event_id: 'evt:gothenburg-sla-01',
      run_id: 'supplier-risk-audit',
      source: 'webhook:carrier',
      mime: 'text/plain',
      instance_page_id: 'instances/vendor/nordic-freight',
      kind: 'user',
      body: 'Q4 OTD dipped to 96.4% (-2.8pp vs 99.2% SLA target).',
      provenance: { source: 'carrier-telemetry' },
    },
    {
      event_id: 'evt:sop-demand-shock-02',
      label_skill: 'sop-plan',
      title: 'S&OP demand shock',
      status: 'inbox',
      at: '2026-12-21T08:12:00Z',
      root_event_id: 'evt:sop-demand-shock-02',
      run_id: null,
      source: 'anofox:monitor',
      mime: 'text/plain',
      instance_page_id: 'instances/sop-plan/q1-2027-emea',
      kind: 'user',
      body: 'MED-1042 forecast shifted +14% above baseline P50.',
      provenance: { model: 'anofox-ensemble-v2' },
    },
    {
      event_id: 'evt:workshop-action-03',
      label_skill: 'workshop',
      title: 'Unassigned workshop action',
      status: 'inbox',
      at: '2026-12-21T08:30:00Z',
      root_event_id: 'evt:workshop-action-03',
      run_id: null,
      source: 'workbench',
      mime: 'text/plain',
      instance_page_id: null,
      kind: 'user',
      body: 'Assign fallback carrier evaluation notes to the right workshop record.',
      provenance: {},
    },
  ],
  has_more: false,
  diagnostics: {
    checked_at: '2026-12-21T08:31:00Z',
    complete: true,
    events: {
      'evt:gothenburg-sla-01': { state: 'ready', reason: 'matched skill vendor' },
      'evt:sop-demand-shock-02': { state: 'queued', reason: 'waiting for runner slot' },
      'evt:workshop-action-03': { state: 'awaiting_assignment', reason: 'no target instance_page_id set' },
    },
  },
};

export const DATAZOO_EVENTS_PAGE = {
  events: [
    {
      event_id: 'evt:supplier-risk-audit-01',
      label_skill: 'vendor',
      title: 'supplier-risk-audit',
      status: 'processed',
      at: '2026-12-20T23:40:00Z',
      root_event_id: 'evt:supplier-risk-audit-01',
      run_id: 'supplier-risk-audit',
      source: 'runner',
      mime: 'text/plain',
      instance_page_id: 'instances/vendor/nordic-freight',
      kind: 'event',
      body: 'Weekly SLA breach review for [[vendor::nordic-freight]].',
      provenance: { runner: { harness: 'claude-code', model: 'claude-sonnet-4-5' } },
    },
  ],
  has_more: false,
};

export const DATAZOO_LINEAGE_RESPONSE = {
  root_event_id: 'evt:supplier-risk-audit-01',
  nodes: [
    {
      id: 'evt:supplier-risk-audit-01',
      type: 'event' as const,
      parent: null,
      state: 'processed',
      title: 'supplier-risk-audit',
      at: '2026-12-20T23:40:00Z',
    },
    {
      id: 'supplier-risk-audit',
      type: 'run' as const,
      parent: 'evt:supplier-risk-audit-01',
      state: 'processed',
      title: 'supplier-risk-audit',
      at: '2026-12-20T23:40:02Z',
      skill: 'vendor',
      page_id: 'instances/vendor/nordic-freight',
      tool_call_count: 2,
    },
  ],
};

export const DATAZOO_CHAT_MESSAGES = {
  messages: [
    {
      chat_group_id: '#supply-chain',
      msg_id: 'msg-101',
      ts: '2026-12-20T23:30:00Z',
      role: 'user',
      author: 'joachim@datazoo.de',
      content: 'Summarize Q1 SLA exposure for [[vendor::nordic-freight]].',
      embedded: true,
    },
    {
      chat_group_id: '#supply-chain',
      msg_id: 'msg-102',
      ts: '2026-12-20T23:30:18Z',
      role: 'assistant',
      author: 'agent:sla-monitor',
      content: 'Nordic Freight shows **6.4% MAPE** on MED-1042 and remains `high` risk tier.',
      embedded: true,
      metadata: { run_id: 'supplier-risk-audit', event_id: 'evt:supplier-risk-audit-01' },
    },
  ],
};

