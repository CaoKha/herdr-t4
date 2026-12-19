// Chats. herdr-chat's agent is a host terminal in a hidden pane of its tab, which panes() lists like any other, and its
// "chat" pane draws it. This layout's (t4-chat) has no host pane, and agents() doesn't list it: its chat pane publishes its
// agent in shared(KEY.chats), keyed by its pane, for shownPanes to show the pane as that agent and withChats to join it to
// agents().
import { shared } from "herdr";
import { KEY } from "./store.js";

// Herdr's program key → the chat's agent id (t4-chat's AGENTS and HERDR_KEYS: keep them the same).
export const CHAT_AGENT = { pi: "pi", claude: "claude", "claude-code": "claude", codex: "codex", agy: "agy", antigravity: "agy", omp: "omp", "oh-my-pi": "omp", devin: "devin" };

/** Whether the chat is installed: layout document `doc` floats the block that takes its commands, t4-chat's or (`mod`)
 *  herdr-chat's new-chat. */
export const chatInstalled = (doc, mod = "t4-chat") => (doc?.floating ?? []).some((f) => f?.content?.mod === mod);

/** The chat agent New tab's row for `program` opens in `space`, or null for its terminal UI: the setting `as` (newAgent) says
 *  Terminal, the chat isn't installed, it has no chat, or the space is another machine's (chats run on this computer only). */
export const chatFor = (program, space, doc, as) => (as !== "terminal" && !space?.machine && chatInstalled(doc) && CHAT_AGENT[program?.key]) || null;

export const isChatHost = (t) => Boolean(t?.labels?.["herdr-chat.chat"] || t?.labels?.["t4-chat.chat"]);
/** A t4-chat host another agent started with `hc run` (chat-host `run`): its parent ends it, never the chat pane that shows it. */
export const isSubAgentChat = (t) => t?.labels?.["t4-chat.role"] === "subagent";
const isChatPane = (p) => p.mod === "chat";
// The chats whose pane is still there: the record of one whose view never closed outlives it.
const t4Chats = (ps) => Object.entries(shared(KEY.chats) ?? {}).filter(([pane]) => ps.some((p) => p.pane === pane)).map(([pane, c]) => ({ ...c, pane }));

/** The chat pane that draws chat host `address`, or null. Two herdr-chats in one tab: null, as panes() doesn't say whose is whose. */
export function chatPaneOf(address, ps, all) {
  const t4 = t4Chats(ps).find((c) => c.host === address);
  if (t4) return ps.find((p) => p.pane === t4.pane);
  if (!isChatHost(all.find((t) => t.address === address))) return null;
  const tab = ps.find((p) => p.terminal === address)?.tab;
  const chats = ps.filter((p) => p.tab === tab && isChatPane(p));
  return chats.length === 1 ? chats[0] : null;
}

/**
 * `list` (agents()) with this layout's chats whose agent runs and has a word: each an agent of its host's address on its chat
 * pane, in space and tab order as agents() are.
 */
export function withChats(list, ps, sp, focusedPane) {
  const at = new Map(sp.flatMap((s, i) => s.tabs.map((c, j) => [c.id, { s, i, c, j }])));
  const chats = t4Chats(ps).filter((c) => c.host && c.status && at.has(c.tab)).map((c) => {
    const { s, c: tab, j } = at.get(c.tab);
    return { address: c.host, pane: c.pane, space: s.id, space_name: s.name, tab: c.tab, tab_index: j, tab_name: tab.name, status: c.status,
      since: c.since, app: c.agent, program: c.program, title: c.title, pane_name: null, seq: 0, pinned: false,
      focused: focusedPane === c.pane, chat: true };
  });
  if (!chats.length) return list;
  const place = (a) => { const x = at.get(a.tab); return x ? x.i * 1e4 + x.j : Infinity; };
  return [...list, ...chats].map((a, n) => [a, n]).sort(([a, m], [b, n]) => place(a) - place(b) || m - n).map(([a]) => a);
}

/** `ps` (panes()) as the person sees them: no chat host's hidden pane, and a chat pane stands for its host's agent (its name,
 *  status and program) with its own pane id, focus and zoom, marked `chat`; a t4-chat one, once it has said, for the agent it
 *  publishes, with no terminal while no host runs. */
export function shownPanes(ps, all) {
  const hosts = new Set(all.filter(isChatHost).map((t) => t.address)), t4 = new Map(t4Chats(ps).map((c) => [c.pane, c]));
  return ps.filter((p) => !hosts.has(p.terminal)).map((p) => {
    const c = t4.get(p.pane);
    if (c) return { ...p, mod: null, chat: true, terminal: c.host, status: c.status, program: c.program, title: c.title, cwd: c.cwd ?? p.cwd };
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
