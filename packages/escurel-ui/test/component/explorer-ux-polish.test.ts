import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import { normalizeNeighbours, type EscurelTransport } from '../../src/transport/types';
import type { Instance, Skill } from '../../src/shared/types';

function makeSkill(partial: Partial<Skill> & Pick<Skill, 'id'>): Skill {
  return {
    description: partial.id,
    required_frontmatter: [],
    optional_frontmatter: [],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'markdown' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'auto',
    ...partial,
  };
}

describe('knowledge-explorer UX polish for data feeds and human labels', () => {
  it('hides helper sql_view feeds under a collapsed Data feeds disclosure, lazy-loads them, and humanizes labels', async () => {
    const listedSkills: string[] = [];
    const skills: Skill[] = [
      makeSkill({ id: 'decision', title: 'Decision' }),
      makeSkill({ id: 'dashboard', title: 'Dashboard', role: 'report' }),
      makeSkill({
        id: 'supplier',
        title: 'Supplier',
        backend: { kind: 'sql_view', instances: 'rows' },
      }),
      makeSkill({
        id: 'sku',
        title: 'SKU',
        backend: { kind: 'sql_view', instances: 'rows' },
      }),
      makeSkill({
        id: 'po_history',
        title: 'PO History',
        role: 'helper',
        backend: { kind: 'sql_view', instances: 'rows' },
      }),
    ];

    const bySkill: Record<string, Instance[]> = {
      decision: [],
      dashboard: [
        {
          page_id: 'markdown/instances/dashboard/q3.md',
          skill: 'dashboard',
          frontmatter: { title: 'Q3 Reliability' },
          at: null,
        },
      ],
      supplier: [
        {
          page_id: 'markdown/instances/supplier/SUP-04.md',
          skill: 'supplier',
          frontmatter: { supplier_id: 'SUP-04', name: 'Castings' },
          at: null,
        },
      ],
      sku: [
        {
          page_id: 'markdown/instances/sku/SKU-401.md',
          skill: 'sku',
          frontmatter: { sku_id: 'SKU-401', description: 'Pump housing' },
          at: null,
        },
      ],
      po_history: [
        {
          page_id: 'markdown/instances/po_history/PO-1-1.md',
          skill: 'po_history',
          frontmatter: { po_id: 'PO-1' },
          at: null,
        },
      ],
    };

    const transport = {
      listTools: async () => ['list_skills', 'list_instances', 'expand', 'search'],
      listSkills: async () => skills,
      listInstances: async (skillId: string) => {
        listedSkills.push(skillId);
        return { instances: bySkill[skillId] ?? [], next_cursor: null };
      },
      listDrafts: async () => [],
      search: async () => ({ hits: [] }),
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await el.bootstrap();
    await el.updateComplete;

    // Raw helper sql_view feed must NOT be eagerly fetched at bootstrap.
    expect(listedSkills).to.not.include('po_history');

    const root = el.shadowRoot!;
    // Report skill (Dashboard) should appear before Decision.
    const primaryRows = [...root.querySelectorAll('section > ul.list .skill-row')].map((b) =>
      b.textContent?.trim(),
    );
    expect(primaryRows[0]).to.include('Dashboard');

    // Data feeds disclosure exists and starts collapsed.
    const feedDetails = root.querySelector('details.data-feeds') as HTMLDetailsElement;
    expect(feedDetails).to.exist;
    expect(feedDetails.open).to.be.false;
    expect(feedDetails.querySelector('summary')?.textContent).to.include('Data feeds (1)');

    // Expand Supplier and SKU to verify human-readable labels.
    const findRow = (name: string) =>
      [...root.querySelectorAll('.skill-row')].find((b) =>
        b.textContent?.includes(name),
      ) as HTMLButtonElement;
    findRow('Supplier').click();
    findRow('SKU').click();
    await el.updateComplete;
    const labels = [...root.querySelectorAll('.instance-row')].map((b) => b.textContent?.trim());
    expect(labels).to.include('Castings');
    expect(labels).to.include('SKU-401 · Pump housing');

    // Clicking the feed row inside Data feeds lazy-loads po_history.
    feedDetails.open = true;
    findRow('PO History').click();
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;
    expect(listedSkills).to.include('po_history');
  });

  it('deduplicates bidirectional neighbours into a single CONNECTIONS row with ↔', async () => {
    const skills: Skill[] = [makeSkill({ id: 'note', title: 'Notes' })];
    const transport = {
      listTools: async () => ['list_skills', 'list_instances', 'expand', 'neighbours', 'search'],
      listSkills: async () => skills,
      listInstances: async () => ({
        instances: [
          {
            page_id: 'markdown/instances/note/alpha.md',
            skill: 'note',
            frontmatter: { title: 'Alpha Note' },
            at: null,
          },
        ],
        next_cursor: null,
      }),
      expand: async (pageId: string) => ({
        page: { page_id: pageId, slug: 'alpha', skill: 'note', page_kind: 'instance' },
        frontmatter: { title: 'Alpha Note' },
        body: 'Body text linking [[beta]]',
        blocks: [],
        wikilinks_out: [],
      }),
      neighbours: async (pageId: string) => ({
        page_id: pageId,
        inbound: [
          { page_id: 'markdown/instances/note/beta.md', direction: 'inbound', title: 'Beta Note' },
          { page_id: 'markdown/instances/note/gamma.md', direction: 'inbound', title: 'Gamma Note' },
        ],
        outbound: [
          { page_id: 'markdown/instances/note/beta.md', direction: 'outbound', title: 'Beta Note' },
          { page_id: 'markdown/instances/note/delta.md', direction: 'outbound', title: 'Delta Note' },
        ],
      }),
      listDrafts: async () => [],
      search: async () => ({ hits: [] }),
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await el.bootstrap();
    await el.updateComplete;

    const root = el.shadowRoot!;
    const noteRow = [...root.querySelectorAll('.skill-row')].find((b) =>
      b.textContent?.includes('Notes'),
    ) as HTMLButtonElement;
    noteRow.click();
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;

    const alphaRow = [...root.querySelectorAll('.instance-row')].find((b) =>
      b.textContent?.includes('Alpha Note'),
    ) as HTMLButtonElement;
    alphaRow.click();
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    const section = root.querySelector('[data-connections-section]')!;
    expect(section).to.exist;
    // 3 unique peers: beta (↔), gamma (←), delta (→)
    expect(section.querySelector('.section-heading .count-badge')?.textContent?.trim()).to.equal('3');
    expect(section.querySelector('.connection-group-head .count-badge')?.textContent?.trim()).to.equal('3');

    const betaLinks = section.querySelectorAll('[data-connection-page="markdown/instances/note/beta.md"]');
    expect(betaLinks).to.have.length(1);
    expect(betaLinks[0]!.querySelector('.connection-dir')?.textContent?.trim()).to.equal('↔');

    const gammaLink = section.querySelector('[data-connection-page="markdown/instances/note/gamma.md"]')!;
    expect(gammaLink.querySelector('.connection-dir')?.textContent?.trim()).to.equal('←');

    const deltaLink = section.querySelector('[data-connection-page="markdown/instances/note/delta.md"]')!;
    expect(deltaLink.querySelector('.connection-dir')?.textContent?.trim()).to.equal('→');
  });

  it('deduplicates real escurel-server neighbours where inbound is a full path and outbound is a slug', async () => {
    const skills: Skill[] = [
      makeSkill({ id: 'note', title: 'Notes' }),
      makeSkill({ id: 'decision', title: 'Decisions' }),
    ];
    const alphaPageId = 'markdown/instances/note/alpha.md';
    const transport = {
      listTools: async () => ['list_skills', 'list_instances', 'expand', 'neighbours', 'search'],
      listSkills: async () => skills,
      listInstances: async (skillId: string) => ({
        instances:
          skillId === 'note'
            ? [
                {
                  page_id: alphaPageId,
                  skill: 'note',
                  frontmatter: { title: 'Alpha Note' },
                  at: null,
                },
              ]
            : [],
        next_cursor: null,
      }),
      expand: async (pageId: string) => ({
        page: { page_id: pageId, slug: 'alpha', skill: 'note', page_kind: 'instance' },
        frontmatter: { title: 'Alpha Note' },
        body: 'Links to [[beta-architecture]] and [[decision::adr-01]]',
        blocks: [],
        wikilinks_out: [],
      }),
      neighbours: async (pageId: string) =>
        normalizeNeighbours(pageId, {
          edges: [
            {
              src_page: 'markdown/instances/note/beta-architecture.md',
              dst_page: pageId,
              link_skill: 'note',
            },
            {
              src_page: pageId,
              dst_page: 'beta-architecture',
              link_skill: 'note',
            },
            {
              src_page: 'markdown/instances/decision/adr-01.md',
              dst_page: pageId,
              link_skill: 'note',
            },
            {
              src_page: pageId,
              dst_page: 'adr-01',
              link_skill: 'decision',
            },
          ],
        }),
      listDrafts: async () => [],
      search: async () => ({ hits: [] }),
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await el.bootstrap();
    await el.updateComplete;

    const root = el.shadowRoot!;
    const noteRow = [...root.querySelectorAll('.skill-row')].find((b) =>
      b.textContent?.includes('Notes'),
    ) as HTMLButtonElement;
    noteRow.click();
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;

    const alphaRow = [...root.querySelectorAll('.instance-row')].find((b) =>
      b.textContent?.includes('Alpha Note'),
    ) as HTMLButtonElement;
    alphaRow.click();
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    const section = root.querySelector('[data-connections-section]')!;
    expect(section).to.exist;
    expect(section.querySelector('.section-heading .count-badge')?.textContent?.trim()).to.equal('2');

    const betaLinks = section.querySelectorAll(
      '[data-connection-page="markdown/instances/note/beta-architecture.md"]',
    );
    expect(betaLinks).to.have.length(1);
    expect(betaLinks[0]!.querySelector('.connection-dir')?.textContent?.trim()).to.equal('↔');
    expect(section.querySelector('[data-connection-page="beta-architecture"]')).to.be.null;

    const adrLinks = section.querySelectorAll(
      '[data-connection-page="markdown/instances/decision/adr-01.md"]',
    );
    expect(adrLinks).to.have.length(1);
    expect(adrLinks[0]!.querySelector('.connection-dir')?.textContent?.trim()).to.equal('↔');
    expect(section.querySelector('[data-connection-page="adr-01"]')).to.be.null;
  });
});
