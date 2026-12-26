import { skillFacts } from '../shared/freshness';
import { errorRowSpec } from './errorRow';
import { InstancePager } from './instancePager';
import { scheduleWords } from '../shared/schedule';
import { requiresWords } from './runtimesModel';
import { autonomyMeaning, backendIcon, backendMeaning, countSkills } from './skillMeaning';
import * as vscode from 'vscode';
import type { EscurelClient, Instance, Skill } from '../client';
import { uriForPage } from '../fs/provider';
import { log } from '../log';
import { connectionStateOf, describeError } from '../errors';
import { instanceRow, type InstanceRow, type SkillRow } from './knowledgeModel';
import { CHAT_CHANNEL_SKILL } from './chatChannelModel';
import { isConflictPageName, type SyncConflict } from './syncConflicts';
import {
  ROLE_ICONS,
  buildSkillTree,
  describeFilter,
  effectiveRole,
  filterSkills,
  knownTags,
  skillAccessibleName,
  type FolderRow,
  type SkillFilter,
} from './skillTree';

type Node =
  | FolderRow
  | SkillRow
  | InstanceRow
  | { kind: 'conflicts'; conflicts: SyncConflict[] }
  | { kind: 'sync_conflict'; conflict: SyncConflict }
  | { kind: 'more'; skill: string; cursor: string }
  | { kind: 'error'; message: string; detail?: string };

const PAGE = 100;

/**
 * Knowledge (SPEC §3.1): Skills → Instances, instances loaded through the
 * `list_instances` cursor a page at a time behind a "Load more…" node.
 * Nothing is cached across refreshes (online only); a failed fetch shows
 * as one error row and the empty state's Reconnect (viewsWelcome).
 */
export class KnowledgeTree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<Node | undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  private readonly pager: InstancePager<InstanceRow>;
  /** What the tree is narrowed to (tag and/or text); empty = everything. Instances are unaffected. */
  private filter: SkillFilter = {};
  /** The skills of the last load: the tag picker offers the tags in use without another round trip. */
  private skills: Skill[] = [];
  private loadedSiblingIds = new Set<string>();
  private view: vscode.TreeView<Node> | undefined;

  constructor(
    private readonly client: () => EscurelClient,
    private readonly loadConflicts?: () => Promise<SyncConflict[]>,
    private readonly epoch: () => number = () => 0,
  ) {
    this.pager = new InstancePager<InstanceRow>(
      async (skill, cursor) => {
        const res = await this.client().listInstancesPage({ skill_id: skill, limit: PAGE, cursor });
        return { rows: res.instances.map((i: Instance) => instanceRow(i)), next: res.next_cursor };
      },
      (row) => row.pageId,
    );
  }

  static register(
    context: vscode.ExtensionContext,
    client: () => EscurelClient,
    loadConflicts?: () => Promise<SyncConflict[]>,
    epoch: () => number = () => 0,
  ): KnowledgeTree {
    const tree = new KnowledgeTree(client, loadConflicts, epoch);
    tree.view = vscode.window.createTreeView('escurel.knowledge', {
      treeDataProvider: tree,
      showCollapseAll: true,
    });
    context.subscriptions.push(tree.view);
    context.subscriptions.push(
      vscode.commands.registerCommand('escurel.filterKnowledgeByTag', () => tree.pickTag()),
      vscode.commands.registerCommand('escurel.filterKnowledge', () => tree.askText()),
      vscode.commands.registerCommand('escurel.clearKnowledgeFilter', () => tree.setFilter({})),
    );
    context.subscriptions.push(
      vscode.commands.registerCommand(
        'escurel.knowledge.loadMore',
        (n: { skill: string; cursor: string }) => tree.loadMore(n.skill, n.cursor),
      ),
    );
    return tree;
  }

  /** Narrow (or, with `{}`, widen) the skill level; the view's message says what is on. */
  setFilter(filter: SkillFilter): void {
    this.filter = filter;
    const on = Boolean(filter.tag?.trim() || filter.text?.trim());
    void vscode.commands.executeCommand('setContext', 'escurel.knowledgeFiltered', on);
    this.changed.fire(undefined);
  }

  private async pickTag(): Promise<void> {
    const opEpoch = this.epoch();
    if (this.skills.length === 0) {
      const loaded = await this.client().listSkills();
      if (opEpoch !== this.epoch()) return;
      this.skills = loaded;
    }
    const tags = knownTags(this.skills);
    if (tags.length === 0) {
      void vscode.window.showInformationMessage(
        'No skill declares a tag yet (tags: [...] on a skill page).',
      );
      return;
    }
    const picked = await vscode.window.showQuickPick(
      tags.map((t) => ({
        label: `$(tag) ${t.tag}`,
        description: `${t.count} ${t.count === 1 ? 'skill' : 'skills'}`,
        tag: t.tag,
      })),
      { placeHolder: 'Show only skills with this tag', matchOnDescription: true },
    );
    if (picked) this.setFilter({ ...this.filter, tag: picked.tag });
  }

  private async askText(): Promise<void> {
    const text = await vscode.window.showInputBox({
      prompt: 'Show only skills whose name, summary, folder or tags contain…',
      value: this.filter.text ?? '',
      placeHolder: 'e.g. supplier',
    });
    if (text !== undefined) this.setFilter({ ...this.filter, text });
  }

  refresh(): void {
    // Retires every fetch in flight: a slow old result must not repopulate the cache.
    this.loadedSiblingIds.clear();
    this.pager.reset();
    this.changed.fire(undefined);
  }

  getTreeItem(n: Node): vscode.TreeItem {
    switch (n.kind) {
      case 'folder': {
        const item = new vscode.TreeItem(
          n.label,
          n.collapsed
            ? vscode.TreeItemCollapsibleState.Collapsed
            : vscode.TreeItemCollapsibleState.Expanded,
        );
        item.id = `folder:${n.path}`;
        item.iconPath = new vscode.ThemeIcon('folder');
        const count = countSkills(n);
        item.description = `${count} ${count === 1 ? 'skill' : 'skills'}`;
        item.tooltip = `${n.path} · ${item.description}`;
        item.contextValue = 'folder';
        item.accessibilityInformation = { label: `folder ${n.path}`, role: 'treeitem' };
        return item;
      }
      case 'skill': {
        const { role, inferred } = effectiveRole(n.skill);
        const item = new vscode.TreeItem(n.label, vscode.TreeItemCollapsibleState.Collapsed);
        // A stable id: VS Code matches rows across a refresh by it, and keeps them expanded.
        item.id = `skill:${n.skill.id}`;
        item.description = n.description;
        const where = n.skill.folder ? `\n\nfolder \`${n.skill.folder}\`` : '';
        const tags = n.skill.tags?.length ? `\n\ntags: ${n.skill.tags.join(', ')}` : '';
        const facts = skillFacts(n.skill, Date.now()).facts;
        const provenance = facts.length ? `\n\n${facts.join(' · ')}` : '';
        const scheduled = scheduleWords(n.skill, new Date());
        const schedule = scheduled ? `\n\n${scheduled.detail}` : '';
        const needs = requiresWords(n.skill.requires);
        const routing = needs ? `\n\n${needs.detail}` : '';
        // Compact on purpose: a tooltip covers the rows below it. One line for role, layer and what the
        // gate means; the data source only when it is not plain markdown.
        const gate = `${n.skill.autonomy ?? 'review'}: ${autonomyMeaning(n.skill.autonomy)}`;
        const source =
          n.skill.backend.kind === 'markdown'
            ? ''
            : `\n\ndata: ${backendMeaning(n.skill.backend.kind)}`;
        item.tooltip = new vscode.MarkdownString(
          `**${n.skill.title ?? n.skill.id}** — ${n.skill.summary ?? n.skill.description}\n\nrole **${role}**${inferred ? ' (inferred)' : ''} · ${n.readOnly ? '_read-only (' + n.skill.layer + ')_' : 'layer ' + n.skill.layer} · ${gate}${source}${where}${tags}${provenance}${schedule}${routing}`,
        );
        // Data that lives outside the knowledge base gets an icon of its own (cloud, plug, table):
        // where the data comes from matters more at a glance than the role.
        item.iconPath = new vscode.ThemeIcon(
          backendIcon(n.skill.backend.kind) ?? ROLE_ICONS[role],
          new vscode.ThemeColor('charts.purple'),
        );
        // The shared-chat mappings (#830) get the admin's "Map Teams conversation…" action.
        item.contextValue = n.readOnly
          ? 'skill.readonly'
          : n.skill.id === CHAT_CHANNEL_SKILL
            ? 'skill.chatChannel'
            : 'skill';
        item.resourceUri = uriForPage(`markdown/skills/${n.skill.id}.md`);
        item.accessibilityInformation = {
          label: skillAccessibleName(n.skill),
          role: 'treeitem',
        };
        return item;
      }
      case 'conflicts': {
        const count = n.conflicts.length;
        const item = new vscode.TreeItem(
          'Sync conflicts',
          vscode.TreeItemCollapsibleState.Expanded,
        );
        item.id = 'knowledge:conflicts';
        item.description = `${count} ${count === 1 ? 'file' : 'files'}`;
        item.iconPath = new vscode.ThemeIcon('warning', new vscode.ThemeColor('charts.orange'));
        item.tooltip = `${count} sync conflict file(s) need attention`;
        item.contextValue = 'conflicts';
        return item;
      }
      case 'sync_conflict': {
        const item = new vscode.TreeItem(n.conflict.label, vscode.TreeItemCollapsibleState.None);
        item.id = `knowledge:conflict:${n.conflict.id}`;
        item.description = n.conflict.kindLabel ?? 'sync conflict';
        item.iconPath = new vscode.ThemeIcon('warning', new vscode.ThemeColor('charts.orange'));
        item.tooltip = n.conflict.localPath ?? n.conflict.pageId ?? n.conflict.label;
        item.contextValue = 'knowledge.syncConflict';
        item.command = {
          command: 'escurel.openConflict',
          title: 'Open sync conflict',
          arguments: [n.conflict],
        };
        return item;
      }
      case 'instance': {
        const isConflict = isConflictPageName(n.pageId, this.loadedSiblingIds);
        const item = new vscode.TreeItem(n.label, vscode.TreeItemCollapsibleState.None);
        item.id = `instance:${n.pageId}`;
        item.description = isConflict
          ? ['sync conflict', n.description].filter(Boolean).join(' · ')
          : n.description;
        item.iconPath = isConflict
          ? new vscode.ThemeIcon('warning', new vscode.ThemeColor('charts.orange'))
          : new vscode.ThemeIcon('symbol-field', new vscode.ThemeColor('charts.blue'));
        // A query page is a method, not a record: it gets its own menu (Preview with parameters).
        item.contextValue = n.pageId.includes('/instances/query/') ? 'instance.query' : 'instance';
        item.resourceUri = uriForPage(n.pageId);
        item.command = {
          command: 'escurel.openInstance',
          title: 'Open instance',
          arguments: [n.pageId],
        };
        return item;
      }
      case 'more': {
        const item = new vscode.TreeItem('Load more…', vscode.TreeItemCollapsibleState.None);
        item.iconPath = new vscode.ThemeIcon('ellipsis');
        item.command = {
          command: 'escurel.knowledge.loadMore',
          title: 'Load more',
          arguments: [n],
        };
        return item;
      }
      case 'error': {
        const spec = errorRowSpec(n.message, n.detail);
        const item = new vscode.TreeItem(spec.label, vscode.TreeItemCollapsibleState.None);
        item.iconPath = new vscode.ThemeIcon('warning', new vscode.ThemeColor('errorForeground'));
        item.tooltip = spec.tooltip;
        item.command = { command: spec.command, title: 'Try again' };
        item.contextValue = 'error';
        return item;
      }
    }
  }

  async getChildren(n?: Node): Promise<Node[]> {
    const opEpoch = this.epoch();
    try {
      if (!n) {
        const [skills, conflicts] = await Promise.all([
          this.client().listSkills(),
          this.loadConflicts ? this.loadConflicts().catch(() => []) : Promise.resolve([]),
        ]);
        if (opEpoch !== this.epoch()) return [];
        await vscode.commands.executeCommand('setContext', 'escurel.connected', true);
        await vscode.commands.executeCommand('setContext', 'escurel.connectionState', 'ok');
        this.skills = skills;
        const shown = filterSkills(skills, this.filter);
        if (this.view) {
          this.view.message = describeFilter(this.filter, shown.length);
          this.view.badge =
            conflicts.length > 0
              ? {
                  value: conflicts.length,
                  tooltip: `${conflicts.length} sync conflict(s)`,
                }
              : undefined;
        }
        const tree = buildSkillTree(shown);
        if (conflicts.length > 0) {
          return [{ kind: 'conflicts', conflicts }, ...tree];
        }
        return tree;
      }
      if (n.kind === 'conflicts') {
        return n.conflicts.map((conflict) => ({ kind: 'sync_conflict' as const, conflict }));
      }
      if (n.kind === 'folder') return n.children;
      if (n.kind === 'skill') {
        try {
          const page = await this.pager.first(n.skill.id);
          if (opEpoch !== this.epoch()) return [];
          for (const row of page.rows) this.loadedSiblingIds.add(row.pageId);
          return this.rows(page);
        } catch (e) {
          if (opEpoch !== this.epoch()) return [];
          // A failure to list ONE skill's rows is a row under that skill, not the whole tree's failure.
          log().warn(`escurel: knowledge tree: instances of ${n.skill.id}: ${describeError(e)}`);
          return [{ kind: 'error', message: "Couldn't load instances.", detail: describeError(e) }];
        }
      }
      return [];
    } catch (e) {
      if (opEpoch !== this.epoch()) return [];
      log().warn(`escurel: knowledge tree: ${describeError(e)}`);
      if (!n) {
        if (this.view) this.view.badge = undefined;
        await vscode.commands.executeCommand('setContext', 'escurel.connected', false);
        // WHY it is not connected decides which welcome text the empty views show.
        await vscode.commands.executeCommand(
          'setContext',
          'escurel.connectionState',
          connectionStateOf(e),
        );
      }
      return [{ kind: 'error', message: describeError(e) }];
    }
  }

  private rows(page: { rows: InstanceRow[]; cursor: string | null }): Node[] {
    const out: Node[] = [...page.rows];
    if (page.cursor)
      out.push({ kind: 'more', skill: page.rows[0]?.skill ?? '', cursor: page.cursor });
    return out;
  }

  private async loadMore(skill: string, cursor: string): Promise<void> {
    try {
      await this.pager.more(skill, cursor);
    } catch (e) {
      // A 401 or 429 here used to escape as an unhandled command rejection.
      log().warn(`escurel: knowledge tree: load more of ${skill}: ${describeError(e)}`);
      void vscode.window.showErrorMessage("Couldn't load more instances. Try again in a moment.");
    }
    this.changed.fire(undefined);
  }
}
