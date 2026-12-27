import { describe, expect, it, vi } from 'vitest';
import {
  HeldDecisionQueue,
  type HeldDecisionScheduler,
} from '../../src/shared/heldDecisionQueue';

function createFakeClock() {
  let now = 1_000;
  let nextId = 1;
  const timers = new Map<number, { fireAt: number; fn: () => void }>();

  const scheduler: HeldDecisionScheduler = {
    setTimeout(fn, ms) {
      const id = nextId++;
      timers.set(id, { fireAt: now + ms, fn });
      return id;
    },
    clearTimeout(handle) {
      timers.delete(handle as number);
    },
  };

  return {
    scheduler,
    now: () => now,
    advance(ms: number) {
      now += ms;
      const due = [...timers.entries()]
        .filter(([, t]) => t.fireAt <= now)
        .sort((a, b) => a[1].fireAt - b[1].fireAt);
      for (const [id, t] of due) {
        if (!timers.has(id)) continue;
        timers.delete(id);
        t.fn();
      }
    },
    activeTimerCount: () => timers.size,
  };
}

describe('HeldDecisionQueue', () => {
  it('holds decisions for default 8000ms before committing', async () => {
    const clock = createFakeClock();
    const queue = new HeldDecisionQueue<{ action: string }>({
      scheduler: clock.scheduler,
      now: clock.now,
    });
    const commit = vi.fn(async () => undefined);

    queue.enqueue('d1', { action: 'approve' }, commit);
    expect(queue.size).toBe(1);
    expect(queue.has('d1')).toBe(true);
    expect(commit).not.toHaveBeenCalled();

    clock.advance(7999);
    expect(commit).not.toHaveBeenCalled();
    expect(queue.size).toBe(1);

    clock.advance(1);
    await Promise.resolve();
    expect(commit).toHaveBeenCalledTimes(1);
    expect(queue.size).toBe(0);
    expect(queue.has('d1')).toBe(false);
  });

  it('cancels a held decision on undo before commit', async () => {
    const clock = createFakeClock();
    const queue = new HeldDecisionQueue<string>({
      holdMs: 8000,
      scheduler: clock.scheduler,
      now: clock.now,
    });
    const commit = vi.fn(async () => undefined);

    queue.enqueue('d1', 'discard', commit);
    expect(queue.undo('d1')).toBe(true);
    expect(queue.undo('d1')).toBe(false);
    expect(queue.size).toBe(0);
    expect(clock.activeTimerCount()).toBe(0);

    clock.advance(10_000);
    await Promise.resolve();
    expect(commit).not.toHaveBeenCalled();
  });

  it('flushNow immediately commits all held items exactly once (single-flight idempotent)', async () => {
    const clock = createFakeClock();
    const queue = new HeldDecisionQueue<string>({
      holdMs: 8000,
      scheduler: clock.scheduler,
      now: clock.now,
    });
    const commit1 = vi.fn(async () => undefined);
    const commit2 = vi.fn(async () => undefined);

    queue.enqueue('d1', 'approve', commit1);
    queue.enqueue('d2', 'discard', commit2);

    const p1 = queue.flushNow();
    const p2 = queue.flushNow();
    await Promise.all([p1, p2]);

    // Advancing clock after flush must not double-commit.
    clock.advance(15_000);
    await Promise.resolve();

    expect(commit1).toHaveBeenCalledTimes(1);
    expect(commit2).toHaveBeenCalledTimes(1);
    expect(queue.size).toBe(0);
    expect(clock.activeTimerCount()).toBe(0);
    expect(queue.undo('d1')).toBe(false);
  });

  it('notifies onChange, onCommitted, and onCommitError cleanly', async () => {
    const clock = createFakeClock();
    const onChange = vi.fn();
    const onCommitted = vi.fn();
    const onCommitError = vi.fn();
    const queue = new HeldDecisionQueue<string>({
      holdMs: 1000,
      scheduler: clock.scheduler,
      now: clock.now,
      onChange,
      onCommitted,
      onCommitError,
    });

    queue.enqueue('ok', 'approve', async () => undefined);
    queue.enqueue('fail', 'discard', async () => {
      throw new Error('boom');
    });
    expect(onChange).toHaveBeenCalledTimes(2);

    await queue.flushNow();
    expect(onCommitted).toHaveBeenCalledWith('ok', 'approve');
    expect(onCommitError).toHaveBeenCalledWith('fail', 'discard', expect.any(Error));
    expect(queue.size).toBe(0);
  });

  it('replaces timer cleanly if the same id is re-enqueued while still held', async () => {
    const clock = createFakeClock();
    const queue = new HeldDecisionQueue<string>({
      holdMs: 5000,
      scheduler: clock.scheduler,
      now: clock.now,
    });
    const first = vi.fn();
    const second = vi.fn();

    queue.enqueue('d1', 'first', first);
    clock.advance(3000);
    queue.enqueue('d1', 'second', second);
    expect(clock.activeTimerCount()).toBe(1);

    clock.advance(4999);
    expect(first).not.toHaveBeenCalled();
    expect(second).not.toHaveBeenCalled();

    clock.advance(1);
    await Promise.resolve();
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledTimes(1);
  });
});
