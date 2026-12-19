// Chats: the agents their chat panes publish, found, focused, shown and joined to agents().
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let paneList = [], ran = [], sharedValues = {};
const src = ["store.js", "chat.js", "zoom.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import .*;\r?\n/gm, "").replace(/^export (function|const) /gm, "$1 ")
  + "\nglobalThis.chat = { chatPaneOf, withChats, focusAgent, shownPanes, chatFor };";
const context = vm.createContext({
  panes: () => paneList, spaces: () => [], prepareSpace() {},
  run: (name, args) => ran.push([name, args]), shared: (k) => sharedValues[k], localStorage: {},
});
vm.runInContext(src, context);
const { chatPaneOf, withChats, focusAgent, shownPanes, chatFor } = context.chat;

// New tab's agent rows open a chat by default: here, with the chat installed, for an agent it has; else its terminal UI.
const withChat = { floating: [{ content: { mod: "t4-chat", props: { role: "commands" } } }] }, here = { machine: null };
assert.equal(chatFor({ key: "claude-code" }, here, withChat, "chat"), "claude");
assert.equal(chatFor({ key: "devin" }, here, withChat, undefined), "devin", "the default is Chat");
assert.equal(chatFor({ key: "claude-code" }, here, withChat, "terminal"), null, "the setting says Terminal");
assert.equal(chatFor({ key: "claude-code" }, { machine: "vps" }, withChat, "chat"), null, "another machine's space");
assert.equal(chatFor({ key: "claude-code" }, here, {}, "chat"), null, "no chat installed");
assert.equal(chatFor({ key: "gemini" }, here, withChat, "chat"), null, "an agent the chat doesn't have");

// A chat has no host pane: its chat pane publishes its agent, which joins agents() in space and tab order once its host runs,
// and focusing that agent goes to the chat pane; a TUI's goes through Herdr.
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
assert.equal(chatPaneOf("t5", t4Panes)?.pane, "p6");
assert.equal(chatPaneOf("t9", t4Panes), null, "a gone pane's record");
assert.equal(chatPaneOf("t1", t4Panes), null, "a TUI");
// The pane, once its chat said, is its agent: its host's address (none while none runs), word, program, title and folder.
assert.deepEqual(JSON.parse(JSON.stringify(shownPanes(t4Panes).map((p) => [p.pane, p.mod ?? null, p.terminal, p.status ?? null, p.title ?? null, p.chat ?? false, p.cwd ?? null]))),
  [["p1", null, "t1", null, null, false, null], ["p6", null, "t5", "working", "Fix it", true, "/w/fix"], ["p7", null, "t7", null, "Pi", true, null]]);
ran = [];
paneList = t4Panes;
focusAgent("t5");
assert.deepEqual(JSON.parse(JSON.stringify(ran)), [["pane.focus", { pane: "p6" }]]);
ran = [];
focusAgent("t1");
assert.deepEqual(JSON.parse(JSON.stringify(ran)), [["agent.focus", { terminal: "t1" }]]);
console.log("ok: chats: found, focused, shown, and this layout's joined to agents()");
