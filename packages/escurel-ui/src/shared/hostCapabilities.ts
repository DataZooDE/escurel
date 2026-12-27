/**
 * The messages a host acts on, by `type`. A component hides an action its host does not list, so no
 * button is ever dead. `undefined` means a host that handles everything (VS Code).
 */
export type HostCapabilities = readonly string[];

export function hostCan(capabilities: HostCapabilities | undefined, action: string): boolean {
  return capabilities === undefined || capabilities.includes(action);
}
