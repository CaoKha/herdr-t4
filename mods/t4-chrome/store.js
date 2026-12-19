// Where the layout keeps what outlives a frame, and under what name: docs/internals/storage.md.

// Every shared key the layout's mods keep data under: `<mod>.<name>` when one mod writes it, `t4.<name>` when several do or it
// is the layout's own. Code names a key only through here.
export const KEY = {
  // homeShown: the wallpaper's picture as Home shows it, for the Home row to draw its part (asciicn-wallpaper writes it).
  homeShown: "t4.homeShown",
  settings: "t4.settings", pins: "t4.pins", notice: "t4.notice", focus: "t4.focus", spaceIcons: "t4.spaceIcons", panels: "t4.panels", projects: "t4.projects",
  home: "t4-tabs.home", compact: "t4-tabs.compact", recent: "t4-tabs.recent",
  agentsRows: "t4-agents.rows", actions: "t4-actions.actions", openTarget: "t4.openTarget",
  openFile: "t4.openFile",
  markdown: "t4-files.markdown",
  // chats: each chat pane's agent, by pane (mods/t4-chat/place.js), for the layout's lists and tabs.
  chats: "t4-chat.chats",
};

// How long the Undo notice can undo (notice.js); the bars that draw it read it too.
export const LIVE_MS = 5000;

// The stamp a popup's close() writes and the control that opens it reads (justClosed in focus.js): `<mod>.closed` when the mod
// is the popup, `<mod>.<popup>Closed` when it also opens as that popup.
export const closedKey = (mod, popup) => popup ? `${mod}.${popup}Closed` : `${mod}.closed`;

// Each page keeps its own line mode; copies of this module run in each mod's localStorage.
export const wrapLines = () => localStorage.getItem("lines.wrap") !== "false";
/** @param {boolean} on */
export const setWrapLines = (on) => localStorage.setItem("lines.wrap", String(on));

/**
 * Reads JSON from `localStorage.getItem(key)`, returning `fallback` when missing, `"null"`, invalid JSON, or mismatched container shape.
 * @param {string} key
 * @param {any} fallback
 * @returns {any}
 */
export function readLocal(key, fallback) {
  try {
    const raw = localStorage.getItem(key);
    if (raw == null) return fallback;
    const parsed = JSON.parse(raw);
    if (parsed == null) return fallback;
    if (Array.isArray(fallback)) return Array.isArray(parsed) ? parsed : fallback;
    if (typeof fallback === "object" && fallback !== null) return typeof parsed === "object" && !Array.isArray(parsed) ? parsed : fallback;
    return parsed;
  } catch {
    return fallback;
  }
}
export const writeLocal = (key, value) => localStorage.setItem(key, JSON.stringify(value));
