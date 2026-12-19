// Where chats are, and what the layout sees of them. A chat's host has no pane: the chat pane says what its agent does in
// shared("t4-chat.chats"), keyed by its pane, for the layout to show the pane as that agent (shared/chat.js). Only the core's
// layout document ("herdr-app") ties a pane to its chat, as panes() lists a mod pane without its props; it is only read
// here. A host whose chat has no pane there is ended.
import { exec, setShared, shared } from "herdr";
import { KEY } from "./store.js";

const HELLO = '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"generation":1}}';
const GET = '{"jsonrpc":"2.0","id":2,"method":"doc.get","params":{"name":"herdr-app"}}';
const DOC_WITHIN = 5000;
// How long a host goes without its chat's pane before it is ended: the app writes a new tab into the document a moment
// after it opens it, and the host may start first.
export const ORPHAN_AFTER = 10000;

/** The app's layout document, or null when the core can't give it. */
export async function readDoc() {
  const r = await exec("sh", ["-c", `printf '%s\\n' '${HELLO}' '${GET}' | hc connect`], { timeout: DOC_WITHIN }).catch(() => null);
  if (r?.code !== 0) return null;
  const answer = r.stdout.split("\n").map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((m) => m?.id === 2);
  return answer?.result?.value ?? null;
}

/** Every chat pane in `doc`: `{ chat, pane, tab }`. */
export function chatPanes(doc) {
  const out = [];
  const walk = (tab, n) => {
    const c = n?.content;
    if (c?.mod === "t4-chat" && c.props?.chat) out.push({ chat: c.props.chat, pane: n.id, tab });
    for (const k of n?.children ?? []) walk(tab, k);
  };
  for (const s of doc?.spaces ?? []) for (const t of s.tabs ?? []) walk(t.id, t.root);
  return out;
}

/**
 * The hosts to end: this computer's (`terminals()` lists other machines' as `<machine>/tN`, and their chats are in their own
 * document) whose chat has had no pane in the document for ORPHAN_AFTER. `missing` (address → since when) is the caller's
 * across reads. A document that can't be read ends nothing.
 */
export function orphans(doc, terms, missing, now) {
  if (!doc?.spaces) return [];
  const open = new Set(chatPanes(doc).map((c) => c.chat));
  // A sub-agent's host is its parent's to end.
  const hosts = terms.filter((t) => t.state === "live" && t.labels?.["t4-chat.chat"] && t.labels["t4-chat.role"] !== "subagent" && !t.address.includes("/"));
  for (const address of missing.keys()) if (!hosts.some((h) => h.address === address)) missing.delete(address);
  const out = [];
  for (const h of hosts) {
    if (open.has(h.labels["t4-chat.chat"])) missing.delete(h.address);
    else if (!missing.has(h.address)) missing.set(h.address, now);
    else if (now - missing.get(h.address) >= ORPHAN_AFTER) out.push(h.address);
  }
  return out;
}

/** What the chat's agent is doing, as an agent's status word; null when there's no agent to speak of. A failed run needs
 *  the person as an ask does (tree.js ownStatus). */
export function chatWord(chat, stand) {
  if (stand.phase !== "linked") return null;
  const s = chat.status;
  if (s.phase === "exited") return s.code === 0 ? null : "blocked";
  if (chat.items.some((x) => x.kind === "ask")) return "blocked";
  return { busy: "working", idle: "idle" }[s.phase] ?? null;
}

/** Puts the chat of `pane` (null: none) in shared state, and drops those of panes not in `ps` (panes()): shared state
 *  outlives a pane whose view never closed, as when the app quits. */
export function report(pane, record, ps) {
  const chats = Object.fromEntries(Object.entries(shared(KEY.chats) ?? {}).filter(([p]) => ps.some((x) => x.pane === p)));
  if (record) chats[pane] = record;
  else delete chats[pane];
  if (JSON.stringify(chats) !== JSON.stringify(shared(KEY.chats) ?? {})) setShared(KEY.chats, chats);
}
