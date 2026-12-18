// herdr-chat's chats, when it's installed: a chat's agent is a host terminal in a hidden pane of its tab, which panes() lists
// like any other, and a "chat" mod pane draws it.

export const isChatHost = (t) => Boolean(t?.labels?.["herdr-chat.chat"]);

/** The "chat" pane that draws chat host `address`, or null. Two chats in one tab: null, as panes() doesn't say whose is whose. */
export function chatPaneOf(address, ps, all) {
  if (!isChatHost(all.find((t) => t.address === address))) return null;
  const tab = ps.find((p) => p.terminal === address)?.tab;
  const chats = ps.filter((p) => p.tab === tab && p.mod === "chat");
  return chats.length === 1 ? chats[0] : null;
}

/** `list` (agents()) with a chat's agent focused while its chat pane is the window's `focusedPane`: Herdr focuses only the
 *  host's own, hidden, pane. */
export const withChatFocus = (list, ps, all, focusedPane) =>
  list.map((a) => (!a.focused && focusedPane && chatPaneOf(a.address, ps, all)?.pane === focusedPane ? { ...a, focused: true } : a));
