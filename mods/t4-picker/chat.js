// Chats: a chat's agent is a host terminal in a hidden pane of its tab, which panes() lists like any other, and a chat mod
// pane draws it. herdr-chat's host is labelled herdr-chat.chat and drawn by "chat"; this layout's, t4-chat.chat and "t4-chat".

// Herdr's program key → the chat's agent id (new-chat's HERDR_AGENTS: keep the two the same).
export const CHAT_AGENT = { pi: "pi", claude: "claude", "claude-code": "claude", codex: "codex", agy: "agy", antigravity: "agy", omp: "omp", "oh-my-pi": "omp", devin: "devin" };

/** Whether the chat is installed: layout document `doc` floats the new-chat block that takes its commands. */
export const chatInstalled = (doc) => (doc?.floating ?? []).some((f) => f?.content?.mod === "new-chat");

/** The chat agent New tab's row for `program` opens in `space`, or null for its terminal UI: the setting `as` (newAgent) says
 *  Terminal, the chat isn't installed, it has no chat, or the space is another machine's (chats run on this computer only). */
export const chatFor = (program, space, doc, as) => (as !== "terminal" && !space?.machine && chatInstalled(doc) && CHAT_AGENT[program?.key]) || null;

export const isChatHost = (t) => Boolean(t?.labels?.["herdr-chat.chat"] || t?.labels?.["t4-chat.chat"]);
const isChatPane = (p) => p.mod === "chat" || p.mod === "t4-chat";

/** The "chat" pane that draws chat host `address`, or null. Two chats in one tab: null, as panes() doesn't say whose is whose. */
export function chatPaneOf(address, ps, all) {
  if (!isChatHost(all.find((t) => t.address === address))) return null;
  const tab = ps.find((p) => p.terminal === address)?.tab;
  const chats = ps.filter((p) => p.tab === tab && isChatPane(p));
  return chats.length === 1 ? chats[0] : null;
}

/** `ps` (panes()) as the person sees them: no chat host's hidden pane, and a chat pane stands for its host's agent (its name,
 *  status and program) with its own pane id, focus and zoom, marked `chat`. */
export function shownPanes(ps, all) {
  const hosts = new Set(all.filter(isChatHost).map((t) => t.address));
  return ps.filter((p) => !hosts.has(p.terminal)).map((p) => {
    if (!isChatPane(p)) return p;
    const host = ps.filter((q) => q.tab === p.tab && hosts.has(q.terminal)), chats = ps.filter((q) => q.tab === p.tab && isChatPane(q));
    if (host.length !== 1 || chats.length !== 1) return p;
    const { mod: _, ...agent } = host[0];
    return { ...agent, chat: true, pane: p.pane, focused: p.focused, zoomed: p.zoomed, movable: p.movable };
  });
}

/** `list` (agents()) with a chat's agent focused while its chat pane is the window's `focusedPane`: Herdr focuses only the
 *  host's own, hidden, pane. */
export const withChatFocus = (list, ps, all, focusedPane) =>
  list.map((a) => (!a.focused && focusedPane && chatPaneOf(a.address, ps, all)?.pane === focusedPane ? { ...a, focused: true } : a));
