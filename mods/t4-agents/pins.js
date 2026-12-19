// Pins, one set for the agents list, its menus and the tab bar, read and written only here (docs/internals/storage.md), so a
// pin made anywhere does the same.
import { shared, setShared } from "herdr";
import { KEY } from "./store.js";

export const pinList = () => shared(KEY.pins) ?? [];
export const setPinned = (list) => setShared(KEY.pins, list);

// First, as T3's: a fresh pin lands where it's looked for.
export function pin(address) {
  const pins = pinList();
  if (!pins.includes(address)) setPinned([address, ...pins]);
}

export function unpin(addresses) {
  const pins = pinList(), gone = pins.filter(p => !addresses.includes(p));
  if (gone.length !== pins.length) setPinned(gone);
}

// Undo: the pins taken (`took`) go back where they stood in `before`, before the next one still pinned; pins made since stay.
export function putBack(before, took) {
  const current = [...pinList()], back = before.filter(p => took.includes(p) && !current.includes(p));
  for (const p of back) {
    const next = before.slice(before.indexOf(p) + 1).find(q => current.includes(q));
    current.splice(next ? current.indexOf(next) : current.length, 0, p);
  }
  if (back.length) setPinned(current);
}

// An agent that moved to another terminal (Continue as chat, Continue as terminal) keeps its pin, where it stood.
export function repin(from, to) {
  const pins = pinList();
  if (pins.includes(from)) setPinned([...new Set(pins.map((p) => (p === from ? to : p)))]);
}

const machineOf = (addr) => (addr.includes("/") ? addr.split("/")[0] : "");

// Whether an address's agent ended, only for machines `all` has heard from: while starting or connecting, a machine's agents
// aren't listed yet.
export function endedIn(all) {
  const heard = new Set(all.map((k) => machineOf(k.address)));
  const live = new Set(all.filter((k) => k.state === "live").map((k) => k.address));
  return (addr) => heard.has(machineOf(addr)) && !live.has(addr);
}

// Drops pins of agents that ended.
export function prunePins(all) {
  const pins = pinList(), ended = endedIn(all);
  const kept = pins.filter((p) => !ended(p));
  if (kept.length !== pins.length) setPinned(kept);
  return kept;
}
