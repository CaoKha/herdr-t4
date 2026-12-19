// Chats. A t4-chat's agent has no pane, and agents() doesn't list it: its chat pane publishes its agent in shared(KEY.chats),
// keyed by its pane, for shownPanes to show the pane as that agent and withChats to join it to agents().
import { shared } from "herdr";
import { KEY } from "./store.js";

// Herdr's program key → the chat's agent id (t4-chat's AGENTS and HERDR_KEYS: keep them the same).
export const CHAT_AGENT = { pi: "pi", claude: "claude", "claude-code": "claude", codex: "codex", agy: "agy", antigravity: "agy", omp: "omp", "oh-my-pi": "omp", devin: "devin" };

/** Whether the chat is installed: layout document `doc` floats the block that takes its commands. */
export const chatInstalled = (doc) => (doc?.floating ?? []).some((f) => f?.content?.mod === "t4-chat");

/** The chat agent New tab's row for `program` opens in `space`, or null for its terminal UI: the setting `as` (newAgent) says
 *  Terminal, the chat isn't installed, it has no chat, or the space is another machine's (chats run on this computer only). */
export const chatFor = (program, space, doc, as) => (as !== "terminal" && !space?.machine && chatInstalled(doc) && CHAT_AGENT[program?.key]) || null;

export const isChatHost = (t) => Boolean(t?.labels?.["t4-chat.chat"]);
/** A t4-chat host another agent started with `hc run` (chat-host `run`): its parent ends it, never the chat pane that shows it. */
export const isSubAgentChat = (t) => t?.labels?.["t4-chat.role"] === "subagent";
// The chats whose pane is still there: the record of one whose view never closed outlives it.
const t4Chats = (ps) => Object.entries(shared(KEY.chats) ?? {}).filter(([pane]) => ps.some((p) => p.pane === pane)).map(([pane, c]) => ({ ...c, pane }));

/** The chat pane that draws chat host `address`, or null. */
export function chatPaneOf(address, ps) {
  const c = t4Chats(ps).find((x) => x.host === address);
  return c ? ps.find((p) => p.pane === c.pane) : null;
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

/** `ps` (panes()) as the person sees them: a chat pane, once it has said, stands for the agent it publishes (its name,
 *  status, program and folder), with its own pane id, focus and zoom, marked `chat`, and no terminal while no host runs. */
export function shownPanes(ps) {
  const t4 = new Map(t4Chats(ps).map((c) => [c.pane, c]));
  return ps.map((p) => {
    const c = t4.get(p.pane);
    return c ? { ...p, mod: null, chat: true, terminal: c.host, status: c.status, program: c.program, title: c.title, cwd: c.cwd ?? p.cwd } : p;
  });
}
