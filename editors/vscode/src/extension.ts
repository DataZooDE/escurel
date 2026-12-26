import { registerSkillImprovement } from './runs/skillImprovementCommand';
import { quietly } from './shared/quiet';
import { exposedApi } from './shared/apiExposure';
import * as vscode from 'vscode';
import { log } from './log';
import { Services } from './services';
import { EscurelAuthProvider } from './auth/provider';
import { EscurelFileSystem } from './fs/provider';
import { registerSkillDiagnostics } from './skills/diagnostics';
import { WikilinkProvider } from './skills/links';
import { KnowledgeTree } from './views/knowledge';
import { InboxTree } from './views/inbox';
import { AwaitingTree } from './views/awaiting';
import {
  compareConflictWithBaseCommand,
  createConflictLoader,
  openBaseFileCommand,
  openConflictCommand,
} from './views/syncConflicts';
import { WorkspaceSwitcher } from './workspace/switcher';
import { readConfig } from './config';
import { PageAsUiEditor } from './editors/pageAsUi';
import { cachingChartFetcher, fetchChart } from './evolve/chartImage';
import { SkillPageEditor } from './editors/skillPage';
import { openPage, resolveCommand, searchCommand } from './commands/search';
import { ReviewController } from './review';
import { ReviewPreviewPanel } from './review/previewPanel';
import { LiveCoordinator } from './live';
import { RunController } from './runs/controller';
import { registerControlCommands } from './runs/controlCommands';
import { adminContextValue } from './runs/adminContext';
import { ThreadController } from './thread/controller';
import { ChatViewProvider } from './chat/chatView';
import { DetailsViewProvider } from './thread/detailsView';
import { buildInspectors } from './thread/inspector';
import { toThreadView } from './thread/threadModel';
import { ThreadsTree } from './views/threads';
import { expandableRows, type OutlineRow } from './views/threadsModel';
import { THREAD_CLOSED_LABEL, loadClosedThreads } from './views/closedThreads';
import { registerThreadCloseCommands } from './views/threadCloseCommands';
import { registerStartInTerminal } from './start/terminal';
import { registerOpenOriginal } from './commands/openOriginal';
import { registerExportSkillMd } from './commands/exportSkillMd';
import { registerStartSkill } from './start/startSkill';
import { registerQueryPreview } from './commands/queryPreview';
import { registerProposeWriteBack } from './editors/proposeWriteBack';
import { registerApprovePlan, setApprovalConfirm } from './start/approvePlan';
import { registerNodeCommands } from './commands/nodeCommands';
import { explainText } from './shared/explain';
import { registerRunnerView, type RunnerTree } from './views/runner';
import { registerUsageView, type UsageTree } from './views/usage';
import { registerAgentsView, type AgentsTree } from './views/agents';
import { registerChatChannelCommands } from './views/chatChannel';
import { registerRuntimesView, type RuntimesTree } from './views/runtimes';
import { registerImportEvolveProblem } from './evolve/importProblem';
import { registerPrepareEvolveTrainingSource } from './evolve/prepareSource';
import { registerEvolveHoldout } from './evolve/registerHoldout';
import { registerEvolveHoldoutCsv } from './evolve/registerHoldoutCsv';
import { registerReviewEvolveRules } from './evolve/reviewRules';
import { registerPrepareEvolveTrainingCsv } from './evolve/prepareCsv';
import { ScenariosTree } from './views/scenarios';
import { FocusMode } from './focus/focusMode';
import { registerFocusSuggestion } from './focus/registerSuggestion';
import { OverviewController } from './overview/controller';
import { InspectorController } from './inspector/controller';
import { InboxPanelController } from './inbox/controller';
import { createContributions, createExtensionApi } from './api';
import { registerHelperCredential } from './api/helperHost';
import type { EscurelExtensionApi } from './api/types';

const EXPLAIN_SCHEME = 'escurel-explain';

/** What `activate` returns — the integration suite drives the extension through it. */
export interface EscurelApi {
  services: Services;
  knowledge: KnowledgeTree;
  inbox: InboxTree;
  awaiting: AwaitingTree;
  review: ReviewController;
  live: LiveCoordinator;
  threads: ThreadController;
  /** The bottom-panel details view of the node selected in a thread. */
  details: DetailsViewProvider;
  /** The Chat view beside Runs. */
  chat: ChatViewProvider;
  runs: RunController;
  threadsTree: ThreadsTree;
  /**
   * The value last published to the `escurel.canAdmin` context key, which greys the admin-only
   * controls. Read from THIS bundle: a test bundle importing the module would see its own copy.
   */
  canAdmin: () => boolean;
  runner: RunnerTree;
  /** The Usage view beside Runs (admin `usage_report`). */
  usage: UsageTree;
  /** The Agents view beside Runs (the `agent` profiles). */
  agents: AgentsTree;
  /** The Runtimes view beside Runs (`list_runtimes`). */
  runtimes: RuntimesTree;
  focus: FocusMode;
  overview: OverviewController;
  /** Test seam: replaces the modal that confirms a plan approval (a modal blocks a headless window). */
  setApprovalConfirm: typeof setApprovalConfirm;
}

export function activate(
  context: vscode.ExtensionContext,
): EscurelExtensionApi & Partial<EscurelApi> {
  const services = new Services(context);
  const apiDeps = {
    client: () => services.client,
    gatewayUrl: () => services.gatewayUrl,
    onDidChange: services.onDidChange,
    subject: () => services.subject(),
    helper: registerHelperCredential(
      context,
      (req) => services.client.mintAgentToken(req),
      () => services.gatewayUrl,
      async () => (await services.tokens.get().catch(() => undefined)) !== undefined,
    ),
  };
  const contributions = createContributions(apiDeps);
  context.subscriptions.push(contributions);
  const focus = FocusMode.register(context, contributions.focusProfiles);
  registerControlCommands(context, services);
  registerNodeCommands(context, services);
  context.subscriptions.push(services);
  const overview = OverviewController.register(context, services, focus, contributions);
  InspectorController.register(context, services);
  InboxPanelController.register(context, services);
  registerStartInTerminal(context, services);
  registerImportEvolveProblem(context, services);
  registerPrepareEvolveTrainingSource(context, services);
  registerPrepareEvolveTrainingCsv(context, services);
  registerEvolveHoldout(context, services);
  registerEvolveHoldoutCsv(context, services);
  registerReviewEvolveRules(context, services);
  registerOpenOriginal(context, services);
  registerExportSkillMd(context, services);
  registerSkillDiagnostics(context, () => services.client);
  WikilinkProvider.register(context);
  const workspaceSwitcher = WorkspaceSwitcher.register(context, {
    gatewayUrl: () => services.gatewayUrl,
    workspace: () => services.workspace,
    tokens: services.tokens,
    onDidChange: services.onDidChange,
    epoch: () => services.epoch,
    autoRefresh: false,
  });
  const conflictLoader = createConflictLoader({
    client: () => services.client,
    gatewayUrl: () => services.gatewayUrl,
    tokens: services.tokens,
    workspace: () => services.workspace,
    epoch: () => services.epoch,
    onCountChange: (count, readyz, epoch) => {
      const defWs =
        typeof readyz?.default_workspace === 'string'
          ? readyz.default_workspace.trim() || undefined
          : undefined;
      workspaceSwitcher.setConflictCount(count, epoch, defWs);
    },
  });
  const knowledge = KnowledgeTree.register(
    context,
    () => services.client,
    () => conflictLoader.load(),
    () => services.epoch,
  );
  const inbox = InboxTree.register(context, () => services.client, contributions.inboxDecorators);
  const awaiting = AwaitingTree.register(
    context,
    () => services.client,
    () => conflictLoader.load(),
    () => services.epoch,
  );
  const runner = registerRunnerView(context, services);
  const usage = registerUsageView(context, services);
  const agents = registerAgentsView(context, services);
  registerChatChannelCommands(context, services, () => knowledge.refresh());
  const runtimes = registerRuntimesView(context, services);
  EscurelFileSystem.register(
    context,
    () => services.client,
    () => awaiting.refresh(),
    () => services.subject(),
    { epoch: () => services.epoch, onDidChange: services.onDidChange },
  );
  registerSkillImprovement(context, services);
  const review = ReviewController.register(
    context,
    () => services.client,
    // A decision changes pages as well as the queue: the record that was waiting for the planner is
    // open in an editor, and it must show its new state, not the one it had before the decision.
    () => {
      awaiting.refresh();
      services.onDidChangeEmit();
    },
    {
      hooks: contributions.reviewHooks,
      gateway: contributions.gateway,
      preview: new ReviewPreviewPanel({
        hooks: contributions.reviewHooks,
        gateway: contributions.gateway,
        extensionUri: context.extensionUri,
      }),
    },
  );
  const live = LiveCoordinator.register(context, services, { inbox, awaiting });
  registerFocusSuggestion(context, focus, services, live);
  const scenarios = ScenariosTree.register(context, () => services.client, services);
  // A comparison click (or any other Evolve event) is the moment the Scenarios view may have moved.
  context.subscriptions.push(
    live.onDidReceiveEvent((event) => {
      if (event.label_skill.startsWith('evolve')) scenarios.refresh();
    }),
  );
  const threadsTree = new ThreadsTree();
  const threadsView = vscode.window.createTreeView('escurel.threads', {
    treeDataProvider: threadsTree,
    showCollapseAll: true,
  });
  threadsView.message = threadsTree.message;
  context.subscriptions.push(threadsView);

  const threads = ThreadController.register(context, services, (loaded) =>
    buildInspectors(toThreadView(loaded), [...loaded.nodes.values()]),
  );

  // The outline follows the thread the user last looked at; closing that panel empties it.
  // A row can be rebuilt (a live reload, a collapse) between asking the tree to reveal it and
  // the tree resolving it, and `reveal` then rejects with 'Cannot resolve tree item'. Nothing
  // waits on a reveal, so that rejection was surfacing as an unhandled one.
  const revealQuietly = (
    row: OutlineRow,
    options: { expand?: number | boolean; select?: boolean; focus?: boolean },
  ): void => {
    void threadsView.reveal(row, options).then(undefined, () => undefined);
  };
  let outlineRoot: string | undefined;
  context.subscriptions.push(
    threads.onDidLoad(({ rootEventId, thread, collapsed }) => {
      if (thread) {
        outlineRoot = rootEventId;
        threadsTree.setThread(toThreadView(thread), collapsed);
        // A row that gains children while the thread is live stays collapsed, so a run that
        // arrives would be hidden until the user noticed and expanded it. Seen in a real
        // window: the canvas showed the new run and the outline did not. Every row the canvas
        // has NOT collapsed is held open; one the user collapsed there is left alone.
        for (const row of expandableRows(threadsTree.getChildren())) {
          revealQuietly(row, { expand: true, select: false, focus: false });
        }
      } else if (outlineRoot === rootEventId) {
        outlineRoot = undefined;
        threadsTree.setThread(undefined);
      }
      threadsView.message = threadsTree.message;
    }),
    // Canvas → outline: a card collapsed on the canvas is collapsed in the tree.
    threads.onDidCollapse(({ rootEventId, collapsed }) => {
      if (rootEventId === outlineRoot) threadsTree.setCollapsed(collapsed);
    }),
    // Canvas → outline: a card selected on the canvas is revealed in the tree.
    threads.onDidSelect(({ rootEventId, nodeId }) => {
      const row = rootEventId === outlineRoot ? threadsTree.rowFor(nodeId) : undefined;
      if (row) revealQuietly(row, { select: true, focus: false });
    }),
    // Outline → canvas: a row selected in the tree selects and scrolls to its card.
    threadsView.onDidChangeSelection((e) => {
      const row = e.selection[0];
      if (row && outlineRoot) threads.select(outlineRoot, row.id);
    }),
  );
  const details = DetailsViewProvider.register(context, threads);
  // The Chat view beside Runs: a question is a run of the `chat` skill, answered as the asker.
  const chat = ChatViewProvider.register(
    context,
    services,
    () => runner.runnerAlive(),
    runner.onDidChangeTreeData,
  );
  const runs = RunController.register(context, services);
  // The Closed group is folded from the `escurel:thread-closed` label listing (no new tool), newest
  // first and bounded (loadClosedThreads): when the live socket connects (at start, and again after every
  // reconnect; NOT a bare call at activation: it would reach the gateway before the token is set, and the
  // 401 closes the shared client under the first real call),
  // live when a close lands, and after this window's own close/reopen. A newer refresh wins over an
  // older one still in flight; a failed refresh keeps what the outline showed (same tenant), and a
  // gateway/auth change clears it first so another tenant's list is never kept.
  let closedSeq = 0;
  const refreshClosed = (): void => {
    const mine = ++closedSeq;
    loadClosedThreads((req) => services.client.listEvents(req)).then(
      (loaded) => {
        if (mine !== closedSeq) return;
        threadsTree.setClosedThreads(loaded.threads);
      },
      () => undefined,
    );
  };
  registerThreadCloseCommands(context, services, {
    getOutlineRoot: () => outlineRoot,
    refreshClosed,
  });
  context.subscriptions.push(
    live.onDidReceiveEvent((event) => {
      if (event.label_skill === THREAD_CLOSED_LABEL) refreshClosed();
    }),
    live.onDidConnect(() => refreshClosed()),
  );
  context.subscriptions.push(
    services.onDidChange(() => {
      void conflictLoader.refresh();
      knowledge.refresh();
      inbox.refresh();
      awaiting.refresh();
      // Another gateway or identity: drop the old tenant's closed list before loading the new one.
      closedSeq += 1;
      threadsTree.setClosedThreads([]);
      refreshClosed();
    }),
  );
  void conflictLoader.load();
  const charts = cachingChartFetcher((comparison, chart) =>
    fetchChart(readConfig().evolveEndpoint, services.auth.refresher, comparison, chart),
  );
  context.subscriptions.push(services.onDidChange(() => charts.clear()));
  PageAsUiEditor.register(
    context,
    () => services.client,
    services.onDidChange,
    contributions,
    charts.fetch,
  );
  SkillPageEditor.register(context, () => services.client, services.onDidChange);

  context.subscriptions.push(
    vscode.commands.registerCommand('escurel.signIn', async () => {
      if (!EscurelAuthProvider.configured()) {
        const hasLocal = readConfig().auth.localTokenFile.trim() !== '';
        void vscode.window.showInformationMessage(
          hasLocal
            ? 'Using local bearer token file (escurel.auth.localTokenFile); OIDC sign-in is not needed.'
            : 'No OIDC issuer is configured (escurel.auth.issuer), so this gateway is used without a token.',
        );
        return;
      }
      try {
        const s = await vscode.authentication.getSession('escurel', [], { createIfNone: true });
        quietly(`Signed in as ${s.account.label}`);
      } catch (e) {
        log().warn(`escurel: sign-in failed: ${(e as Error).message}`);
        void vscode.window.showErrorMessage(
          'Sign-in did not work. Check the gateway address and the sign-in provider, then try again. Details are in the Escurel output log.',
        );
      }
    }),
    vscode.commands.registerCommand('escurel.signOut', async () => {
      await services.auth.removeSession();
      quietly('Signed out');
    }),
    vscode.commands.registerCommand('escurel.refresh', () => services.onDidChangeEmit()),
    // A proposal is read as the page it would create: VS Code's own Markdown preview renders its tables.
    vscode.commands.registerCommand('escurel.reviewPreview', () =>
      vscode.commands.executeCommand('markdown.showPreviewToSide'),
    ),
    vscode.commands.registerCommand('escurel.search', () => searchCommand(() => services.client)),
    vscode.commands.registerCommand('escurel.resolve', (link?: string) =>
      resolveCommand(() => services.client, link),
    ),
    vscode.commands.registerCommand('escurel.openPage', (pageId: string) => openPage(pageId)),
    vscode.commands.registerCommand('escurel.openConflict', (arg?: unknown) =>
      openConflictCommand(arg),
    ),
    vscode.commands.registerCommand('escurel.openBaseFile', (arg?: unknown) =>
      openBaseFileCommand(arg),
    ),
    vscode.commands.registerCommand('escurel.compareConflictWithBase', (arg?: unknown) =>
      compareConflictWithBaseCommand(arg),
    ),
    vscode.commands.registerCommand('escurel.openInstance', (arg: string | { pageId: string }) =>
      openPage(typeof arg === 'string' ? arg : arg.pageId),
    ),
    vscode.commands.registerCommand(
      'escurel.viewSkill',
      (arg: string | { skill: { id: string } } | { skill: string }) => {
        const id =
          typeof arg === 'string' ? arg : typeof arg.skill === 'string' ? arg.skill : arg.skill.id;
        return openPage(`markdown/skills/${id}.md`);
      },
    ),
    vscode.commands.registerCommand(
      'escurel.showRaw',
      (arg?: string | vscode.Uri | { pageId?: string; body?: string | null }) => {
        const pageId =
          typeof arg === 'string'
            ? arg
            : arg instanceof vscode.Uri
              ? arg.path.replace(/^\//, 'markdown/')
              : arg?.pageId;
        if (pageId) return openPage(pageId, true);
        if (typeof arg === 'object' && arg && 'body' in arg && arg.body) {
          return vscode.workspace
            .openTextDocument({ content: arg.body, language: 'markdown' })
            .then((doc) => vscode.window.showTextDocument(doc, { preview: true }));
        }
        const uri = vscode.window.activeTextEditor?.document.uri;
        if (uri?.scheme === 'escurel') return vscode.window.showTextDocument(uri);
        return undefined;
      },
    ),

    vscode.commands.registerCommand('escurel.showDetails', () =>
      vscode.commands.executeCommand('escurel.details.focus'),
    ),
    vscode.commands.registerCommand('escurel.showRunner', () =>
      vscode.commands.executeCommand('escurel.runner.focus'),
    ),
    vscode.commands.registerCommand('escurel.focusCanvas', () => {
      const shown = details.current();
      if (shown) threads.focusCanvas(shown.rootEventId);
      else
        void vscode.window.showInformationMessage('Open a thread first, then select a node in it.');
    }),
    // 'Explain this view': how events, skills, runs, changesets and instances connect, in plain words.
    // A named document, so the preview tab is titled for what it is and not 'Preview Untitled-1'.
    vscode.workspace.registerTextDocumentContentProvider(EXPLAIN_SCHEME, {
      provideTextDocumentContent: () => explainText(),
    }),
    vscode.commands.registerCommand('escurel.explainView', async () => {
      await vscode.commands.executeCommand(
        'markdown.showPreviewToSide',
        vscode.Uri.from({ scheme: EXPLAIN_SCHEME, path: '/How things connect in Escurel.md' }),
      );
    }),
    vscode.commands.registerCommand('escurel.focusRuns', () =>
      vscode.commands.executeCommand('escurel.runner.focus'),
    ),
    vscode.commands.registerCommand('escurel.focusAwaiting', () =>
      vscode.commands.executeCommand('escurel.awaiting.focus'),
    ),
    vscode.commands.registerCommand('escurel.focusInbox', () =>
      vscode.commands.executeCommand('escurel.inbox.focus'),
    ),
    vscode.commands.registerCommand('escurel.focusKnowledge', () =>
      vscode.commands.executeCommand('escurel.knowledge.focus'),
    ),

    registerStartSkill(context, services),
    registerProposeWriteBack(services),
    registerApprovePlan(context, services),
  );
  registerQueryPreview(context, services);
  log().info('escurel: activated');
  // Other extensions can read an extension's `exports`. Every mode gets the versioned public API (no
  // token in it). The service graph, which holds the token store, goes only to the test, e2e and demo
  // harnesses (Test / Development mode).
  return exposedApi(
    context.extensionMode === vscode.ExtensionMode.Production,
    createExtensionApi(apiDeps, contributions),
    {
      services,
      knowledge,
      inbox,
      awaiting,
      review,
      live,
      threads,
      details,
      chat,
      runs,
      threadsTree,
      canAdmin: adminContextValue,
      runner,
      usage,
      agents,
      runtimes,
      focus,
      overview,
      setApprovalConfirm,
    },
  );
}

export function deactivate(): void {}
