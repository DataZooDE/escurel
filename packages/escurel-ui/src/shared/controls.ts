export type ControlAction = 'cancel' | 'inject' | 'retry' | 'requeue' | 'pause' | 'resume';

export type ControlRequest =
  | { action: 'cancel'; runId: string; targetPageId?: string }
  | { action: 'inject'; runId: string; text: string; targetPageId?: string }
  | { action: 'retry'; runId: string; targetPageId?: string }
  | { action: 'requeue'; runId: string; targetPageId?: string }
  | { action: 'pause' }
  | { action: 'resume' };
