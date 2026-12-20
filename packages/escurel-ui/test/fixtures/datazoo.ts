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
