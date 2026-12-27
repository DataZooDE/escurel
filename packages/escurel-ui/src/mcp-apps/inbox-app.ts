import '../components/inbox-panel/inbox-panel';
import type { EscurelInboxPanel } from '../components/inbox-panel/inbox-panel';
import { McpAppTransport, type McpAppToolResult } from '../transport/mcp-app';
import { errorText } from '../transport/errors';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelInboxPanel | undefined;
let pendingEventId: string | undefined;
let pendingDraftId: string | undefined;
let pendingError: string | undefined;
let pendingNotice: string | undefined;
let activeToolName: string | undefined;

interface InboxToolPayload {
  ok?: unknown;
  status?: unknown;
  event_id?: unknown;
  page_id?: unknown;
  instance_page_id?: unknown;
  title?: unknown;
  filename?: unknown;
  error?: unknown;
  message?: unknown;
  events?: unknown;
}

function asTrimmedString(value: unknown): string | undefined {
  return typeof value === 'string' && value.trim() ? value.trim() : undefined;
}

function showError(message: string): void {
  if (mounted) mounted.reportError(message);
  else pendingError = message;
}

function showNotice(message: string): void {
  if (mounted) mounted.showNotice(message);
  else pendingNotice = message;
}

function selectEvent(eventId: string): void {
  if (mounted) mounted.selectEventById(eventId);
  else pendingEventId = eventId;
}

function selectDraft(draftId: string): void {
  if (mounted) mounted.selectDraftById(draftId);
  else pendingDraftId = draftId;
}

function applyToolInput(params: Record<string, unknown>): void {
  const toolName = asTrimmedString(params.name);
  if (toolName) activeToolName = toolName;
  const args = (params.arguments ?? params) as Record<string, unknown>;
  const eventId = asTrimmedString(args.event_id);
  if (eventId) {
    selectEvent(eventId);
    return;
  }
  const draftId = asTrimmedString(args.draft_id);
  if (draftId) {
    selectDraft(draftId);
  }
}

function applyToolResult(result: McpAppToolResult): void {
  const toolName = activeToolName;
  activeToolName = undefined;

  if (result.error) {
    showError(result.error.message);
    return;
  }

  const data = result.data as InboxToolPayload | null;
  if (!data || typeof data !== 'object') {
    if (mounted) void mounted.refresh();
    return;
  }

  if (data.ok === false) {
    const msg = asTrimmedString(data.message) ?? asTrimmedString(data.error) ?? 'Tool call failed.';
    showError(msg);
    return;
  }

  const eventId = asTrimmedString(data.event_id);
  const pageId = asTrimmedString(data.page_id);
  const instancePageId = asTrimmedString(data.instance_page_id);
  const status = asTrimmedString(data.status)?.toLowerCase();
  const label = asTrimmedString(data.title) ?? asTrimmedString(data.filename);

  if (toolName === 'dismiss_event' || status === 'dismissed') {
    if (eventId && pendingEventId === eventId) pendingEventId = undefined;
    showNotice(eventId ? `Dismissed event ${eventId}.` : 'Event dismissed.');
  } else if (toolName === 'assign_event' || (instancePageId && eventId && status !== 'inbox')) {
    if (eventId && pendingEventId === eventId) pendingEventId = undefined;
    showNotice(
      instancePageId
        ? `Assigned ${eventId ? `event ${eventId}` : 'event'} to ${instancePageId}.`
        : `Assigned event ${eventId}.`,
    );
  } else if (toolName === 'ingest_upload' || Boolean(pageId)) {
    const parkedInInbox = Boolean(eventId) && (status === 'inbox' || (!status && !pageId));
    if (parkedInInbox && eventId) {
      selectEvent(eventId);
    } else if (pageId) {
      if (eventId && pendingEventId === eventId) pendingEventId = undefined;
      showNotice(label ? `Saved "${label}" to ${pageId}.` : `Saved upload to ${pageId}.`);
    } else if (eventId && !status) {
      selectEvent(eventId);
    } else {
      showNotice(label ? `Saved "${label}".` : 'Upload saved.');
    }
  } else if (toolName === 'list_inbox' || Array.isArray(data.events)) {
    // Refresh the unified Inbox + Drafts view below.
  } else if (eventId) {
    selectEvent(eventId);
  }

  if (mounted) void mounted.refresh();
}

function ensureQuickCaptureStyles(): void {
  if (document.getElementById('mcp-quick-capture-styles')) return;
  const style = document.createElement('style');
  style.id = 'mcp-quick-capture-styles';
  style.textContent = `
    dialog[data-mcp-quick-capture] {
      width: min(440px, calc(100vw - 32px));
      padding: 16px 18px;
      border-radius: 10px;
      border: 1px solid var(--vscode-widget-border, #E2E8F0);
      background: var(--vscode-editor-background, #FFFFFF);
      color: var(--vscode-foreground, #0F172A);
      box-shadow: 0 18px 48px rgba(15, 23, 42, 0.18);
      font: inherit;
    }
    dialog[data-mcp-quick-capture]::backdrop {
      background: rgba(15, 23, 42, 0.28);
    }
    .mcp-qc-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      margin-bottom: 12px;
    }
    .mcp-qc-head h2 {
      margin: 0;
      font-size: 1.05em;
      font-weight: 600;
    }
    .mcp-qc-form {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }
    .mcp-qc-field {
      display: flex;
      flex-direction: column;
      gap: 4px;
    }
    .mcp-qc-field label {
      font-size: 0.84em;
      font-weight: 500;
      color: var(--vscode-descriptionForeground, #475569);
    }
    .mcp-qc-field input,
    .mcp-qc-field textarea {
      font: inherit;
      padding: 6px 8px;
      border-radius: 6px;
      border: 1px solid var(--vscode-input-border, #CBD5E1);
      background: var(--vscode-input-background, #FFFFFF);
      color: var(--vscode-input-foreground, #0F172A);
      box-sizing: border-box;
      width: 100%;
    }
    .mcp-qc-field textarea {
      min-height: 84px;
      resize: vertical;
    }
    .mcp-qc-error {
      font-size: 0.86em;
      color: var(--vscode-errorForeground, #B91C1C);
      display: none;
    }
    .mcp-qc-error[data-visible='true'] {
      display: block;
    }
    .mcp-qc-actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 4px;
    }
    .mcp-qc-actions button {
      font: inherit;
      padding: 6px 12px;
      border-radius: 6px;
      border: 1px solid var(--vscode-widget-border, #CBD5E1);
      background: var(--vscode-button-secondaryBackground, #F1F5F9);
      color: var(--vscode-button-secondaryForeground, #0F172A);
      cursor: pointer;
    }
    .mcp-qc-actions button[type='submit'] {
      background: var(--vscode-button-background, #0B4F4A);
      color: var(--vscode-button-foreground, #FFFFFF);
      border-color: transparent;
      font-weight: 600;
    }
    .mcp-qc-actions button:disabled {
      opacity: 0.55;
      cursor: not-allowed;
    }
  `;
  document.head.append(style);
}

let quickCaptureDialog: HTMLDialogElement | undefined;
let quickCaptureOpenFn: (() => void) | undefined;

function getQuickCaptureOpener(): () => void {
  if (quickCaptureOpenFn) return quickCaptureOpenFn;
  ensureQuickCaptureStyles();

  const dialog = document.createElement('dialog');
  dialog.setAttribute('data-mcp-quick-capture', '');
  dialog.setAttribute('aria-labelledby', 'mcp-qc-title');

  const head = document.createElement('div');
  head.className = 'mcp-qc-head';
  const heading = document.createElement('h2');
  heading.id = 'mcp-qc-title';
  heading.textContent = 'Quick Capture';
  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.setAttribute('aria-label', 'Close');
  closeBtn.textContent = '×';
  head.append(heading, closeBtn);

  const form = document.createElement('form');
  form.className = 'mcp-qc-form';

  const makeField = (labelText: string, inputEl: HTMLInputElement | HTMLTextAreaElement, id: string) => {
    const wrap = document.createElement('div');
    wrap.className = 'mcp-qc-field';
    const label = document.createElement('label');
    label.htmlFor = id;
    label.textContent = labelText;
    inputEl.id = id;
    wrap.append(label, inputEl);
    return wrap;
  };

  const titleInput = document.createElement('input');
  titleInput.type = 'text';
  titleInput.name = 'title';
  titleInput.placeholder = 'Short summary';

  const bodyInput = document.createElement('textarea');
  bodyInput.name = 'body';
  bodyInput.placeholder = 'Paste a note, update, or context…';

  const skillInput = document.createElement('input');
  skillInput.type = 'text';
  skillInput.name = 'skill';
  skillInput.placeholder = 'Optional skill label (leave blank to upload note)';

  const errEl = document.createElement('div');
  errEl.className = 'mcp-qc-error';
  errEl.setAttribute('role', 'alert');

  const actions = document.createElement('div');
  actions.className = 'mcp-qc-actions';
  const cancelBtn = document.createElement('button');
  cancelBtn.type = 'button';
  cancelBtn.textContent = 'Cancel';
  const submitBtn = document.createElement('button');
  submitBtn.type = 'submit';
  submitBtn.textContent = 'Capture';
  actions.append(cancelBtn, submitBtn);

  form.append(
    makeField('Title', titleInput, 'mcp-qc-title-input'),
    makeField('Note', bodyInput, 'mcp-qc-body-input'),
    makeField('Skill label', skillInput, 'mcp-qc-skill-input'),
    errEl,
    actions,
  );
  dialog.append(head, form);
  document.body.append(dialog);

  const setErr = (msg: string) => {
    errEl.textContent = msg;
    if (msg) errEl.setAttribute('data-visible', 'true');
    else errEl.removeAttribute('data-visible');
  };

  const close = () => {
    if (dialog.open) dialog.close();
  };

  closeBtn.addEventListener('click', close);
  cancelBtn.addEventListener('click', close);
  dialog.addEventListener('click', (e) => {
    if (e.target === dialog) close();
  });

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const title = titleInput.value.trim();
    const body = bodyInput.value.trim();
    const skill = skillInput.value.trim();
    if (!title && !body) {
      setErr('Enter a title or note to capture.');
      return;
    }
    setErr('');
    submitBtn.disabled = true;
    const op = skill
      ? transport
          .captureEvent({
            label_skill: skill,
            source: 'mcp-app',
            mime: 'text/plain',
            ...(title ? { title } : {}),
            ...(body ? { body } : {}),
          })
          .then((res) => ({ toolName: 'capture_event', data: res }))
      : transport
          .ingestUpload({
            content: body || title,
            content_type: 'text/plain',
            ...(title ? { title } : {}),
            park_in_inbox: true,
          })
          .then((res) => ({ toolName: 'ingest_upload', data: res }));

    void op
      .then(({ toolName, data }) => {
        titleInput.value = '';
        bodyInput.value = '';
        skillInput.value = '';
        close();
        activeToolName = toolName;
        applyToolResult({ data });
      })
      .catch((err) => {
        setErr(errorText(err));
      })
      .finally(() => {
        submitBtn.disabled = false;
      });
  });

  quickCaptureDialog = dialog;
  quickCaptureOpenFn = () => {
    setErr('');
    if (!dialog.open) dialog.showModal();
    titleInput.focus();
  };
  return quickCaptureOpenFn;
}

transport.onToolInput(applyToolInput);
transport.onToolResult(applyToolResult);

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void (async () => {
  // SEP-1865: initialize host handshake BEFORE mounting the component.
  await transport
    .initialize({ name: 'escurel-inbox', version: '0.1.0' })
    .catch(() => undefined);
  const el = document.createElement('escurel-inbox-panel') as EscurelInboxPanel;
  el.inlinePreview = true;
  if (pendingEventId) {
    el.initialEventId = pendingEventId;
    pendingEventId = undefined;
  }
  if (pendingDraftId) {
    el.initialDraftId = pendingDraftId;
    pendingDraftId = undefined;
  }
  el.addEventListener('escurel-quick-capture', () => {
    getQuickCaptureOpener()();
  });
  el.transport = transport;
  mounted = el;
  root.replaceChildren(el);
  if (pendingError) {
    el.reportError(pendingError);
    pendingError = undefined;
  }
  if (pendingNotice) {
    el.showNotice(pendingNotice);
    pendingNotice = undefined;
  }
  if (quickCaptureDialog && !quickCaptureDialog.isConnected) {
    document.body.append(quickCaptureDialog);
  }
})();
