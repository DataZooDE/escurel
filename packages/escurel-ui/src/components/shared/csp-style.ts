import { noChange } from 'lit';
import { Directive, directive, PartType, type ElementPart, type PartInfo } from 'lit/directive.js';

export type CspStyleMap = Readonly<Record<string, string | number | null | undefined>>;

/**
 * Strict-CSP (`style-src 'self'`) element directive that applies dynamic styles exclusively
 * via CSSOM (`el.style.setProperty` / `removeProperty`), NEVER `setAttribute('style', ...)`.
 *
 * Unlike Lit's built-in `styleMap`, this never returns a style attribute string on the first
 * render, so it produces zero CSP violations under Tauri Desktop and sandboxed MCP App iframes.
 */
class CspStyleDirective extends Directive {
  private prev = new Map<string, string>();

  constructor(partInfo: PartInfo) {
    super(partInfo);
    if (partInfo.type !== PartType.ELEMENT) {
      throw new Error('cspStyle() can only be used in element position (<div ${cspStyle(...)}>).');
    }
  }

  override render(_styles: CspStyleMap) {
    return noChange;
  }

  override update(part: ElementPart, [styles]: [CspStyleMap]) {
    const el = part.element as HTMLElement | SVGElement;
    const style = el.style;
    const next = new Map<string, string>();
    for (const [prop, raw] of Object.entries(styles)) {
      if (raw === null || raw === undefined || raw === '') continue;
      next.set(prop, String(raw));
    }
    for (const key of this.prev.keys()) {
      if (!next.has(key)) style.removeProperty(key);
    }
    for (const [key, val] of next) {
      if (this.prev.get(key) !== val) style.setProperty(key, val);
    }
    this.prev = next;
    return noChange;
  }
}

export const cspStyle = directive(CspStyleDirective);
