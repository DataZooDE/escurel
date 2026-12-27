import * as vscode from 'vscode';
import { EscurelError, type EscurelClient } from '../client';
import { log } from '../log';
import { pageIdFromPath, pathForPage, readPageMarkdown } from './read';
import { writeSkill } from './write';
import { draftForPage, writeInstanceDraft } from './draftWrite';

export const SCHEME = 'escurel';

export function uriForPage(pageId: string): vscode.Uri {
  return vscode.Uri.from({ scheme: SCHEME, path: pathForPage(pageId) });
}

/**
 * `escurel:` — skills read-write directly (save = `update_page` with read-time
 * `content_sha256`), instances read-write through personal drafts (SPEC §8 M2).
 * Directory listings come from `list_skills` / `list_instances` so the
 * Explorer-style views can walk the tree; nothing is cached across reads
 * (SPEC §1: online only).
 */
export class EscurelFileSystem implements vscode.FileSystemProvider, vscode.Disposable {
  private readonly emitter = new vscode.EventEmitter<vscode.FileChangeEvent[]>();
  readonly onDidChangeFile = this.emitter.event;
  /** The hash each open page was last read at, keyed by path — the CAS base for its next save. */
  private readonly baseSha = new Map<string, string | undefined>();
  private readonly degraded = new Set<string>();
  private readonly disposables: vscode.Disposable[] = [];
  private lastEpoch: number;

  constructor(
    private readonly client: () => EscurelClient,
    private readonly refreshAwaiting?: () => void,
    private readonly subject?: () => Promise<string | undefined>,
    private readonly connection?: { epoch: () => number; onDidChange: vscode.Event<void> },
  ) {
    this.lastEpoch = connection?.epoch() ?? 0;
    if (connection) {
      this.disposables.push(
        connection.onDidChange(() => {
          const next = connection.epoch();
          if (next !== this.lastEpoch) {
            this.lastEpoch = next;
            this.resetWorkspaceState();
          }
        }),
      );
    }
  }

  static register(
    context: vscode.ExtensionContext,
    client: () => EscurelClient,
    refreshAwaiting?: () => void,
    subject?: () => Promise<string | undefined>,
    connection?: { epoch: () => number; onDidChange: vscode.Event<void> },
  ): EscurelFileSystem {
    const fs = new EscurelFileSystem(client, refreshAwaiting, subject, connection);
    context.subscriptions.push(
      fs,
      vscode.workspace.registerFileSystemProvider(SCHEME, fs, { isCaseSensitive: true }),
    );
    return fs;
  }

  resetWorkspaceState(): void {
    this.baseSha.clear();
    this.degraded.clear();
  }

  dispose(): void {
    for (const d of this.disposables) d.dispose();
  }

  private currentEpoch(): number {
    return this.connection?.epoch() ?? 0;
  }

  watch(): vscode.Disposable {
    return new vscode.Disposable(() => undefined);
  }

  async stat(uri: vscode.Uri): Promise<vscode.FileStat> {
    const p = pageIdFromPath(uri.path);
    if (!p) throw vscode.FileSystemError.FileNotFound(uri);
    if (!p.pageId) return { type: vscode.FileType.Directory, ctime: 0, mtime: 0, size: 0 };
    const page = await this.read(uri, p.pageId);
    // The size must describe what `readFile` will hand back — the draft's bytes
    // when there is one, or VS Code truncates the document to the page's length.
    const text =
      p.kind === 'instance' ? ((await this.ownDraft(p.pageId))?.content ?? page.text) : page.text;
    return {
      type: vscode.FileType.File,
      ctime: 0,
      mtime: Date.now(),
      size: Buffer.byteLength(text),
      permissions: undefined,
    };
  }

  async readDirectory(uri: vscode.Uri): Promise<[string, vscode.FileType][]> {
    const p = pageIdFromPath(uri.path);
    if (!p || p.pageId) throw vscode.FileSystemError.FileNotADirectory(uri);
    switch (p.kind) {
      case 'root':
        return [
          ['skills', vscode.FileType.Directory],
          ['instances', vscode.FileType.Directory],
        ];
      case 'skills-root':
        return (await this.client().listSkills()).map((s) => [`${s.id}.md`, vscode.FileType.File]);
      case 'instances-root':
        return (await this.client().listSkills()).map((s) => [s.id, vscode.FileType.Directory]);
      case 'instances-skill': {
        const out: [string, vscode.FileType][] = [];
        for await (const page of this.client().listInstances({ skill_id: p.skill!, limit: 500 })) {
          for (const i of page.instances)
            out.push([i.page_id.replace(/^markdown\/instances\//, ''), vscode.FileType.File]);
        }
        return out;
      }
      default:
        throw vscode.FileSystemError.FileNotADirectory(uri);
    }
  }

  async readFile(uri: vscode.Uri): Promise<Uint8Array> {
    const p = pageIdFromPath(uri.path);
    if (!p?.pageId) throw vscode.FileSystemError.FileNotFound(uri);
    // Always read the page first: its hash is what a new draft is taken against,
    // and the degraded-read warning belongs to the page too.
    const page = await this.read(uri, p.pageId);
    if (p.kind !== 'instance') return Buffer.from(page.text, 'utf8');

    // An instance with work in progress reads as THAT WORK, not as the page.
    // Two reasons, and the first is not cosmetic: an instance save lands in a
    // draft, so the page never changes, and an editor that re-read the page
    // would find its buffer different from the file it just saved and stay
    // dirty for ever — every close prompting to save changes that are already
    // safe. The second is that reopening the file should show what you were
    // writing, not the version you were writing against; the review diff reads
    // the page directly (`readPageMarkdown`), so its base side is unaffected.
    const draft = await this.ownDraft(p.pageId);
    return Buffer.from(draft?.content ?? page.text, 'utf8');
  }

  /** This caller's own open draft for `pageId`, if any; never somebody else's. */
  private async ownDraft(pageId: string) {
    const subject = await this.subject?.().catch(() => undefined);
    return draftForPage(this.client(), pageId, subject).catch(() => undefined);
  }

  private async read(uri: vscode.Uri, pageId: string) {
    const opEpoch = this.currentEpoch();
    let page;
    try {
      page = await readPageMarkdown(this.client(), pageId);
    } catch (e) {
      throw this.mapError(uri, e);
    }
    if (!page) throw vscode.FileSystemError.FileNotFound(uri);
    if (opEpoch !== this.currentEpoch()) {
      throw vscode.FileSystemError.Unavailable('escurel: workspace changed while reading page');
    }
    this.baseSha.set(uri.path, page.sha256);
    if (page.degraded) {
      if (!this.degraded.has(uri.path))
        log().warn(
          `escurel: ${pageId} was reassembled from frontmatter + body (the gateway sent no raw content); a save may change its formatting`,
        );
      this.degraded.add(uri.path);
    } else this.degraded.delete(uri.path);
    return page;
  }

  async writeFile(uri: vscode.Uri, content: Uint8Array): Promise<void> {
    const p = pageIdFromPath(uri.path);
    if (!p?.pageId) throw vscode.FileSystemError.FileNotFound(uri);
    if (!this.baseSha.has(uri.path)) {
      throw vscode.FileSystemError.Unavailable(
        'escurel: page was not loaded in the current workspace. Reload it before saving.',
      );
    }
    const opEpoch = this.currentEpoch();
    const prevSha = this.baseSha.get(uri.path);
    const text = Buffer.from(content).toString('utf8');
    try {
      if (p.kind === 'skill') {
        // A skill is authored directly on the page; an instance is proposed.
        await writeSkill(this.client(), p.pageId, text, prevSha);
        // Re-read the hash for the next save (the gateway is the authority on what it stored).
        // If the re-read fails or returns no hash, retain prevSha rather than clearing to undefined
        // so CAS protection is never silently disabled on the next save.
        const fresh = await readPageMarkdown(this.client(), p.pageId).catch(() => undefined);
        if (opEpoch === this.currentEpoch()) {
          if (fresh?.sha256) {
            this.baseSha.set(uri.path, fresh.sha256);
          } else if (prevSha !== undefined) {
            this.baseSha.set(uri.path, prevSha);
          }
        }
      } else if (p.kind === 'instance') {
        // A skill is authored, an instance is proposed: instance saves route through a personal draft.
        const res = await writeInstanceDraft(
          this.client(),
          p.pageId,
          text,
          prevSha,
          await this.subject?.().catch(() => undefined),
        );
        // Said once, when the draft appears: that an edit is HELD rather than
        // written is the surprising part, and repeating it on every save of the
        // same draft would be noise.
        if (res.created) {
          void vscode.window.showInformationMessage(
            `Held as draft ${res.draftId} — it is in "Awaiting you" until you promote it`,
          );
        }
        this.refreshAwaiting?.();
      } else {
        throw vscode.FileSystemError.NoPermissions(
          'escurel: only skills and instances can be saved',
        );
      }
    } catch (e) {
      throw this.mapError(uri, e);
    }
    this.emitter.fire([{ type: vscode.FileChangeType.Changed, uri }]);
  }

  /** The head, when the last save was refused as a conflict, so the caller can offer a diff. */
  private mapError(uri: vscode.Uri, e: unknown): Error {
    if (e instanceof EscurelError) {
      switch (e.kind) {
        case 'not_found':
          return vscode.FileSystemError.FileNotFound(uri);
        case 'forbidden':
        case 'layer_read_only':
        case 'admin_required':
        case 'unauthorized':
          return vscode.FileSystemError.NoPermissions(`escurel: ${e.message}`);
        case 'conflict':
          return vscode.FileSystemError.Unavailable(
            `escurel: the page changed on the gateway since you opened it (conflict). Reload it and re-apply your edit.`,
          );
        case 'refused':
          return vscode.FileSystemError.Unavailable(
            `escurel: refused — ${e.issues?.map((i) => `${i.code}: ${i.message}`).join('; ') ?? e.message}`,
          );
        default:
          return vscode.FileSystemError.Unavailable(`escurel: ${e.kind}: ${e.message}`);
      }
    }
    return e instanceof Error ? e : new Error(String(e));
  }

  delete(): void {
    throw vscode.FileSystemError.NoPermissions('escurel: pages are not deleted from the editor');
  }
  rename(): void {
    throw vscode.FileSystemError.NoPermissions('escurel: pages are not renamed from the editor');
  }
  createDirectory(): void {
    throw vscode.FileSystemError.NoPermissions("escurel: the tree is the gateway's");
  }
}
