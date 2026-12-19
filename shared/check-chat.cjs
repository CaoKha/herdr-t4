// herdr-chat's chats: a host's chat pane is found in its tab, it counts as the viewed agent there, and focusing it goes to the chat.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let paneList = [], termList = [], ran = [];
const src = ["chat.js", "zoom.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import .*;\r?\n/gm, "").replace(/^export (function|const) /gm, "$1 ")
  + "\nglobalThis.chat = { chatPaneOf, withChatFocus, focusAgent, shownPanes, chatFor };";
const context = vm.createContext({
  panes: () => paneList, terminals: () => termList, spaces: () => [], prepareSpace() {},
  run: (name, args) => ran.push([name, args]),
});
vm.runInContext(src, context);
const { chatPaneOf, withChatFocus, focusAgent, shownPanes, chatFor } = context.chat;

// New tab's agent rows open a chat by default: here, with the chat installed, for an agent it has; else its terminal UI.
const withChat = { floating: [{ content: { mod: "new-chat", props: { role: "commands" } } }] }, here = { machine: null };
assert.equal(chatFor({ key: "claude-code" }, here, withChat, "chat"), "claude");
assert.equal(chatFor({ key: "devin" }, here, withChat, undefined), "devin", "the default is Chat");
assert.equal(chatFor({ key: "claude-code" }, here, withChat, "terminal"), null, "the setting says Terminal");
assert.equal(chatFor({ key: "claude-code" }, { machine: "vps" }, withChat, "chat"), null, "another machine's space");
assert.equal(chatFor({ key: "claude-code" }, here, {}, "chat"), null, "no chat installed");
assert.equal(chatFor({ key: "gemini" }, here, withChat, "chat"), null, "an agent the chat doesn't have");

const host = { address: "t2", labels: { "herdr-chat.chat": "c-1" } };
termList = [{ address: "t1", labels: {} }, host];
const tab = (focusedChat = false) => [
  { pane: "p1", terminal: "t1", tab: "a", focused: false },
  { pane: "p2", terminal: "t2", tab: "b", focused: false },
  { pane: "p3", terminal: null, mod: "chat", tab: "b", focused: focusedChat },
];

// A host's chat pane is the one in its tab; a TUI has none, and two chats in a tab can't be told apart.
paneList = tab();
assert.equal(chatPaneOf("t2", paneList, termList)?.pane, "p3");
assert.equal(chatPaneOf("t1", paneList, termList), null);
assert.equal(chatPaneOf("t2", [...paneList, { pane: "p4", terminal: null, mod: "chat", tab: "b" }], termList), null, "two chats");

// The host is focused while its chat pane is the window's focus, not merely its own tab's.
const list = [{ address: "t1", focused: false }, { address: "t2", focused: false }];
assert.deepEqual(withChatFocus(list, tab(true), termList, "p3").map((a) => a.focused), [false, true]);
assert.deepEqual(withChatFocus(list, tab(true), termList, "p1").map((a) => a.focused), [false, false], "a tab out of view");
assert.deepEqual(withChatFocus(list, tab(true), termList, null).map((a) => a.focused), [false, false]);

// Focusing a chat's agent goes to its chat pane, not the hidden host; a TUI's goes through Herdr.
paneList = tab();
ran = [];
focusAgent("t2");
assert.deepEqual(JSON.parse(JSON.stringify(ran)), [["pane.focus", { pane: "p3" }]]);
ran = [];
focusAgent("t1");
assert.deepEqual(JSON.parse(JSON.stringify(ran)), [["agent.focus", { terminal: "t1" }]]);

// As the person sees them: no hidden host pane, and the chat pane stands for its agent with its own id, focus and zoom.
const seen = shownPanes([tab()[0], { pane: "p2", terminal: "t2", tab: "b", focused: false, zoomed: false, status: "done", title: "pi" }, { pane: "p3", terminal: null, mod: "chat", tab: "b", focused: true, zoomed: true, title: "Chat" }], termList);
assert.deepEqual(JSON.parse(JSON.stringify(seen.map((p) => [p.pane, p.terminal, p.mod ?? null, p.status ?? null, p.focused, p.zoomed ?? null]))),
  [["p1", "t1", null, null, false, null], ["p3", "t2", null, "done", true, true]]);
// Two chats in a tab: the hosts still go, and each chat stays a mod pane.
const two = shownPanes([...tab(), { pane: "p4", terminal: null, mod: "chat", tab: "b" }], termList);
assert.deepEqual(two.map((p) => [p.pane, p.mod ?? null]), [["p1", null], ["p3", "chat"], ["p4", "chat"]]);

// This layout's own chat: its host's label and its "t4-chat" pane, the same way.
const t4Host = { address: "t5", labels: { "t4-chat.chat": "c-9" } };
const t4Tab = [{ pane: "p5", terminal: "t5", tab: "c", focused: false, status: "working" }, { pane: "p6", terminal: null, mod: "t4-chat", tab: "c", focused: true }];
assert.equal(chatPaneOf("t5", t4Tab, [t4Host])?.pane, "p6");
assert.deepEqual(shownPanes(t4Tab, [t4Host]).map((p) => [p.pane, p.terminal, p.status ?? null, p.chat ?? false]), [["p6", "t5", "working", true]]);
