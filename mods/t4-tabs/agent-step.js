import { KEY } from "./store.js";

// The Agents list's rows, shown or hidden. Home can arrive before the list's view catches up.
export function agentStep(read, spaces, by) {
  const { order = [], view = null } = read(KEY.agentsRows) ?? {};
  const home = read(KEY.home);
  if (view === null || spaces.some(s => s.active && s.machine === null && s.id === home)) {
    return (by > 0 ? order[0] : order.at(-1)) ?? null;
  }
  const at = order.indexOf(view);
  return at < 0 ? null : order[at + by] ?? null;
}
