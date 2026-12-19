// Chats: herdr-chat's host's chat pane is found in its tab, it counts as the viewed agent there, and focusing it goes to the
// chat; this layout's are the agents their chat panes publish.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let paneList = [], termList = [], ran = [], sharedValues = {};
const src = ["store.js", "chat.js", "zoom.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import .*;\r?\n/gm, "").replace(/^export (function|const) /gm, "$1 ")
  + "\nglobalThis.chat = { chatPaneOf, withChatFocus, withChats, focusAgent, shownPanes, chatFor };";
const context = vm.createContext({
  panes: () => paneList, terminals: () => termList, spaces: () => [], prepareSpace() {},
  run: (name, args) => ran.push([name, args]), shared: (k) => sharedValues[k], localStorage: {},
});
vm.runInContext(src, context);
const { chatPaneOf, withChatFocus, withChats, focusAgent, shownPanes, chatFor } = context.chat;

// New tab's agent rows open a chat by default: here, with the chat installed, for an agent it has; else its terminal UI.
const withChat = { floating: [{ content: { mod: "t4-chat", props: { role: "commands" } } }] }, here = { machine: null };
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

// This layout's own chat has no host pane: its chat pane publishes its agent, which joins agents() in space and tab order
// once its host runs, and focusing that agent goes to the chat pane.
const sp = [{ id: "s1", name: "one", tabs: [{ id: "a", name: "A" }, { id: "c", name: "C" }] }, { id: "s2", name: "two", tabs: [{ id: "d", name: "D" }] }];
const t4Panes = [{ pane: "p1", terminal: "t1", tab: "a" }, { pane: "p6", terminal: null, mod: "t4-chat", tab: "c" }, { pane: "p7", terminal: null, mod: "t4-chat", tab: "c" }];
sharedValues["t4-chat.chats"] = {
  p6: { tab: "c", host: "t5", status: "working", since: 7, title: "Fix it", agent: "claude", program: { key: "claude" }, cwd: "/w/fix" },
  p7: { tab: "c", host: "t7", status: null, since: 0, title: "Pi", agent: "pi", program: null },
  p9: { tab: "c", host: "t9", status: "idle", since: 1, title: "gone", agent: "pi", program: null },
};
const agentsNow = [{ address: "t1", tab: "a" }, { address: "t3", tab: "d" }];
const joined = withChats(agentsNow, t4Panes, sp, "p6");
assert.deepEqual(JSON.parse(JSON.stringify(joined.map((a) => [a.address, a.pane ?? null, a.status ?? null, a.space ?? null, a.tab_index ?? null, a.focused ?? null]))),
  [["t1", null, null, null, null, null], ["t5", "p6", "working", "s1", 1, true], ["t3", null, null, null, null, null]], "no word, or a pane gone: no agent");
assert.equal(withChats(agentsNow, [t4Panes[0]], sp, null), agentsNow);
assert.equal(chatPaneOf("t5", t4Panes, [])?.pane, "p6");
assert.equal(chatPaneOf("t9", [...t4Panes, { pane: "p10", terminal: "t9", tab: "d" }, { pane: "p11", terminal: null, mod: "chat", tab: "d" }],
  [{ address: "t9", labels: { "herdr-chat.chat": "x" } }])?.pane, "p11", "a gone pane's record doesn't take its host's address");
// The pane, once its chat said, is its agent: its host's address (none while none runs), word, program, title and folder.
assert.deepEqual(JSON.parse(JSON.stringify(shownPanes(t4Panes, []).map((p) => [p.pane, p.mod ?? null, p.terminal, p.status ?? null, p.title ?? null, p.chat ?? false, p.cwd ?? null]))),
  [["p1", null, "t1", null, null, false, null], ["p6", null, "t5", "working", "Fix it", true, "/w/fix"], ["p7", null, "t7", null, "Pi", true, null]]);
ran = [];
paneList = t4Panes;
focusAgent("t5");
assert.deepEqual(JSON.parse(JSON.stringify(ran)), [["pane.focus", { pane: "p6" }]]);
console.log("ok: chats: found, focused, shown, and this layout's joined to agents()");
