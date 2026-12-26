export interface HeldDecisionScheduler {
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

export interface HeldDecisionEntry<T> {
  id: string;
  item: T;
  enqueuedAt: number;
  commitAt: number;
}

export interface HeldDecisionQueueOptions<T> {
  holdMs?: number;
  scheduler?: HeldDecisionScheduler;
  now?: () => number;
  onChange?: (entries: readonly HeldDecisionEntry<T>[]) => void;
  onCommitted?: (id: string, item: T) => void;
  onCommitError?: (id: string, item: T, error: unknown) => void;
}

interface InternalEntry<T> extends HeldDecisionEntry<T> {
  commitFn: () => Promise<unknown> | unknown;
  timer: unknown;
}

const DEFAULT_HOLD_MS = 8000;

function defaultScheduler(): HeldDecisionScheduler {
  return {
    setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
    clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
  };
}

/**
 * Pure held-send Undo state machine.
 * Decisions are held for `holdMs` (default 8000ms) before executing `commitFn`.
 * Guarantees single-flight idempotent commit across timer expiration and `flushNow()`.
 */
export class HeldDecisionQueue<T> {
  readonly holdMs: number;
  private readonly scheduler: HeldDecisionScheduler;
  private readonly now: () => number;
  private readonly onChange?: (entries: readonly HeldDecisionEntry<T>[]) => void;
  private readonly onCommitted?: (id: string, item: T) => void;
  private readonly onCommitError?: (id: string, item: T, error: unknown) => void;

  private readonly entries = new Map<string, InternalEntry<T>>();
  private readonly inFlight = new Map<string, Promise<void>>();

  constructor(options: HeldDecisionQueueOptions<T> = {}) {
    this.holdMs = options.holdMs ?? DEFAULT_HOLD_MS;
    this.scheduler = options.scheduler ?? defaultScheduler();
    this.now = options.now ?? Date.now;
    this.onChange = options.onChange;
    this.onCommitted = options.onCommitted;
    this.onCommitError = options.onCommitError;
  }

  get size(): number {
    return this.entries.size;
  }

  get pending(): readonly HeldDecisionEntry<T>[] {
    return [...this.entries.values()].map(({ id, item, enqueuedAt, commitAt }) => ({
      id,
      item,
      enqueuedAt,
      commitAt,
    }));
  }

  has(id: string): boolean {
    return this.entries.has(id);
  }

  get(id: string): HeldDecisionEntry<T> | undefined {
    const entry = this.entries.get(id);
    if (!entry) return undefined;
    return { id: entry.id, item: entry.item, enqueuedAt: entry.enqueuedAt, commitAt: entry.commitAt };
  }

  enqueue(id: string, item: T, commitFn: () => Promise<unknown> | unknown): void {
    const existing = this.entries.get(id);
    if (existing) {
      this.scheduler.clearTimeout(existing.timer);
    }
    const enqueuedAt = this.now();
    const commitAt = enqueuedAt + this.holdMs;
    const timer = this.scheduler.setTimeout(() => {
      void this.commitOne(id);
    }, this.holdMs);
    this.entries.set(id, { id, item, enqueuedAt, commitAt, commitFn, timer });
    this.emitChange();
  }

  undo(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry) return false;
    this.scheduler.clearTimeout(entry.timer);
    this.entries.delete(id);
    this.emitChange();
    return true;
  }

  async flushNow(): Promise<void> {
    const ids = [...this.entries.keys()];
    const pendingCommits = ids.map((id) => this.commitOne(id));
    await Promise.all([...pendingCommits, ...this.inFlight.values()]);
  }

  private commitOne(id: string): Promise<void> {
    const entry = this.entries.get(id);
    if (!entry) {
      return this.inFlight.get(id) ?? Promise.resolve();
    }
    this.scheduler.clearTimeout(entry.timer);
    this.entries.delete(id);
    this.emitChange();

    const task = (async () => {
      try {
        await entry.commitFn();
        this.onCommitted?.(entry.id, entry.item);
      } catch (err) {
        this.onCommitError?.(entry.id, entry.item, err);
      } finally {
        this.inFlight.delete(id);
      }
    })();

    this.inFlight.set(id, task);
    return task;
  }

  private emitChange(): void {
    this.onChange?.(this.pending);
  }
}
