/** Resolve the effective light/dark theme from explicit `data-theme` attributes or OS preference. */
export function detectVizTheme(host?: Element | null): 'light' | 'dark' {
  const explicit =
    host?.getAttribute('data-theme') ??
    host?.closest?.('[data-theme]')?.getAttribute('data-theme') ??
    (typeof document !== 'undefined'
      ? document.documentElement?.getAttribute('data-theme') ??
        document.body?.getAttribute('data-theme')
      : null);
  if (explicit === 'dark') return 'dark';
  if (explicit === 'light') return 'light';
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}
