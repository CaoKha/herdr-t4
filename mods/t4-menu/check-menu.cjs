// Loads the menu in a fake `herdr`: a tab's and a pane's Close go through the tab bar; the rest is Herdr's own; its list moves as every popup's.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// An element that keeps what it's given: its id, children, handlers and style.
function el() {
  const node = { items: [], handlers: {}, style: {} };
  const proxy = new Proxy(node, { get(target, key) {
    if (key in target) return target[key];
    return (...args) => {
      if (key === "when") { if (args[0]) args[1](proxy); }
      else if (key === "child") node.items.push(args[0]);
      else if (key === "children") node.items.push(...args[0]);
      else if (key === "id") node.key = args[0];
      else if (key === "on_mouse_down" || key === "on_mouse_up" || key === "on_action") {
        const at = `${key}:${args[0]}`, was = node.handlers[at], now = args[1];
        node.handlers[at] = was ? (...e) => { was(...e); return now(...e); } : now;
      }
      else if (key.startsWith("on_")) node.handlers[key] = args[0];
      else node.style[key] = args.length === 1 ? args[0] : args;
      return proxy;
    };
  } });
  return proxy;
}
const find = (node, id) => !node || typeof node !== "object" ? null : node.key === id ? node : node.items.map((c) => find(c, id)).find(Boolean) ?? null;
const rowAt = (tree, i) => tree.items[i]?.items.at(-1);
const rowNamed = (node, label) => !node || typeof node !== "object" ? null
  : node.style.accessibility_label === label ? node : node.items.map((n) => rowNamed(n, label)).find(Boolean) ?? null;
const theme = { selected: "#selected", hover: "#hover", foreground: "#fg", muted: "#muted", dim: "#dim", border: "#border", popover: "#pop", working: "#blue", blocked: "#amber", done: "#green", accent: "#accent", ansi1: "#red" };
let target = {}, calls = [], closed = [], state = {}, opened = 0, zoom = 1, view = { width: 1200, height: 800 }, mouse = { x: 0, y: 0 };
let terms = [{ address: "t1", labels: {} }], agentList = [], keyList = [], machineList = [{ name: null, layout: "ready" }];
let spaceList = [{ id: "s1", active: true, folder: "/work/p1", tabs: [{ id: "b1" }] }];
let paneList = [{ pane: "p1", tab: "b1", terminal: "t1", cwd: "/work/s1" }];
let layoutDoc = {};
let focusState = {}, keyReads = 0;
let now = Date.now();
// tip.js's keyLabel, as on a Mac: what every key hint in the layout is written with.
const tipScope = vm.createContext({ window: () => ({ platform: "macos" }), keys: () => keyList });
vm.runInContext(fs.readFileSync(path.join(__dirname, "tip.js"), "utf8").replace(/^import .*;\r?\n/gm, "").replace(/^export /gm, "") + "\nglobalThis.keyLabel = keyLabel;", tipScope);
// button.js in a scope of its own: its tint() and project.js's share a name in one bundle.
const buttonScope = vm.createContext({ ui: (n) => n, div: el, h_flex: el, svg: (path) => { const n = el(); n.style.path = path; return n; }, glow: () => () => {}, alpha: (c) => c });
vm.runInContext(fs.readFileSync(path.join(__dirname, "button.js"), "utf8").replace(/^import .*;\r?\n/gm, "").replace(/^export /gm, "") + "\nglobalThis.ghostButton = ghostButton; globalThis.DISABLED = DISABLED;", buttonScope);
const context = vm.createContext({
  ui: (n) => n,
  Date: class extends Date { static now() { return now; } },
  checking: () => false,
  // menu-row.js's: button.js's and tip.js's (no row here is disabled).
  DISABLED: buttonScope.DISABLED, ghostButton: (...a) => buttonScope.ghostButton(...a), glow: () => () => {}, tip: (_v, _t, _id, _label, el) => el,
  View: class {}, div: el, svg: (path) => { const n = el(); n.style.path = path; return n; }, image: (path) => { const n = el(); n.style.path = path; return n; }, v_flex: el, h_flex: el,
  run: (name, args) => calls.push(args === undefined ? [name] : [name, args]), props: () => target, closeOverlay: (id) => { closed.push(id); }, openOverlay: (spec) => { calls.push(["overlay", spec]); return `o${++opened}`; },
  window: { viewport_size: () => view, mouse_position: () => mouse },
  theme: () => theme, keys: () => { keyReads++; return keyList; }, settings: () => ({ zoom }), zoom: () => zoom, monoFont: () => "JetBrains Mono", terminals: () => [...terms], agents: () => [...agentList], spaces: () => spaceList, panes: () => paneList, machines: () => machineList, layout: () => layoutDoc, focused: () => focusState, exec: async () => ({ code: 1 }),
  shared: (k) => state[k], setShared: (k, v) => { state[k] = v; }, hc: async () => ({ code: 0 }), notify() {},
  knownAgents: async () => [{ name: "Claude Code", run: ["claude"], installed: true, icon: "agents/claude.svg" }, { name: "Codex", run: ["codex"], installed: false }],
  keyLabel: (k) => tipScope.keyLabel(k),
});
const src = ["store.js", "color.js", "pins.js", "space-arrival.js", "name.js", "program.js", "known-agents.js", "list.js", "menu-row.js", "git.js", "project.js", "chat.js", "main.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import .*;\r?\n/gm, "").replace("export default class", "globalThis.Menu = class").replace(/^export /gm, "");
vm.runInContext(src, context);
// Timers run when the test says time has passed.
let pending = [];
const schedule = (ms, f, repeat) => {
  const t = { at: now + ms, f, cancel() { pending = pending.filter((x) => x !== t); }, repeat };
  pending.push(t);
  return t;
};
const timer = { after: (ms, f) => schedule(ms, f, 0), every: (ms, f) => schedule(ms, f, ms) };
let notifications = 0;
const cx = { notify() { notifications++; }, stop_propagation() {}, spawn() {}, timer, focus_handle: () => { const h = { focused: 0, focus() { h.focused++; } }; return h; } };
const elapse = (ms) => {
  now += ms;
  for (const t of [...pending]) {
    if (!pending.includes(t) || t.at > now) continue;
    if (t.repeat) t.at = now + t.repeat; else t.cancel();
    t.f(cx);
  }
};
const choose = (props, label) => {
  target = props; calls = [];
  const menu = new context.Menu(); menu.init(props, cx);
  rowNamed(menu.render(), label)?.handlers.on_click({}, { ...cx, write_to_clipboard: (text) => calls.push(["clipboard", text]) });
  return JSON.parse(JSON.stringify(calls));
};

assert.deepEqual(choose({ tab: "tab", target: { id: "b1", space: "s1" } }, "Close"), [["t4-tabs.close-tab:b1"]], "a tab's Close asks and leaves first");
assert.deepEqual(choose({ tab: "pane", target: { pane: "p1", terminal: "t1" } }, "Close pane"), [["t4-tabs.close-pane:p1"]], "so does a pane's");
assert.deepEqual(choose({ tab: "pane", target: { pane: "p1", terminal: "t1" } }, "Copy address"), [["clipboard", "t1"]], "Copy address puts the terminal's address on the clipboard");
assert.ok(!vm.runInContext("items", context)({ tab: "pane", target: { pane: "p1" } }, null).some((it) => it[0] === "Copy address"), "a mod pane has no address to copy");
const block = vm.runInContext("items", context)({ tab: "pane", target: { pane: "block", terminal: "t1" } }, null).map((it) => it[0]);
assert.ok(block.includes("Copy address") && !["Split right", "Split down", "Zoom pane", "Close pane"].some((l) => block.includes(l)), "a terminal outside a tab has no pane to split, zoom or close");
assert.deepEqual(choose({ tab: "tab", target: { id: "b1", space: "s1" } }, "Rename"), [["tab.rename", { id: "b1" }]], "the rest is Herdr's");
// New tab names its space to t4-tabs, in view or not.
for (const active of [true, false]) {
  spaceList[0].active = active;
  assert.deepEqual(choose({ tab: "tab", target: { id: "b1", space: "s1" } }, "New tab"), [["t4-tabs.new:s1"]], `a tab's, its space ${active ? "in view" : "elsewhere"}`);
  assert.deepEqual(choose({ tab: "space", target: { id: "s1" } }, "New tab"), [["t4-tabs.new:s1"]], `a space's, ${active ? "in view" : "elsewhere"}`);
}
spaceList[0].active = true;
assert.deepEqual(choose({ tab: "tab", target: { id: "b1" } }, "New tab"), [["t4-tabs.new:s1"]], "with no space named, the one in view");
// New tab's menu (the tab bar's +): Terminal, then the agents installed where the space is, as last reported; one picked starts
// through t4-tabs with its name, each part URI-encoded.
{
  const items = vm.runInContext("items", context), labels = (agents) => JSON.parse(JSON.stringify(items({ tab: "new-tab", target: { space: "s1" } }, null, agents).map((it) => [it[0], it[4]])));
  assert.deepEqual(labels(null), [["Terminal", 0], ["Checking installed agents…", 1]], "before any answer, saying so");
  assert.deepEqual(labels([{ name: "Claude Code", run: ["claude"] }]), [["Terminal", 0], ["Claude Code", 1]]);
  vm.runInContext('globalThis.t4KnownAgents = new Map([["", [{ name: "Claude Code", run: ["claude"], installed: true }]]])', context);
  assert.deepEqual(choose({ tab: "new-tab", target: { space: "s1" } }, "Terminal"), [["t4-tabs.new:s1"]], "Terminal: t4-tabs' own new tab, in that space");
  assert.deepEqual(choose({ tab: "new-tab", target: { space: "s1" } }, "Claude Code"), [["t4-tabs.new-agent:s1:Claude%20Code"]]);
}
spaceList[0].active = true;
assert.deepEqual(choose({ tab: "space", target: { id: "s1" } }, "Close"), [["space.close", { id: "s1" }]], "a space's Close is Herdr's, which asks itself");

// A pane's menu as drawn: each row's icon t4-menu's own, at the layout's 1.75 (t4-tokens P4), Split down's not Split right's;
// the right column only keys, written as the tooltips and New write them; Copy address shows no address there.
{
  keyList = [{ section: "global", action: "pane.split:right", keys: "cmd-d" }, { section: "global", action: "pane.split:down", keys: "cmd-shift-d" }, { section: "layout:herdr-t4", action: "pane.zoom", keys: "cmd-shift-enter" }];
  target = { tab: "pane", target: { pane: "p1", terminal: "t1" } };
  const m = new context.Menu(); m.init({}, cx);
  const rows = vm.runInContext("items", context)(target, null).map((it, i) => {
    const row = rowAt(m.render(), i), walk = (n) => !n || typeof n !== "object" ? [] : [n, ...n.items.flatMap(walk)];
    const icon = walk(row).find((n) => typeof n.style.path === "string")?.style.path, words = walk(row).flatMap((n) => n.items.filter((x) => typeof x === "string"));
    return { label: it[0], icon, hint: words.filter((w) => w && w !== it[0]) };
  });
  const row = (label) => rows.find((r) => r.label === label);
  for (const r of rows) {
    assert.match(r.icon, /^mods\/t4-menu\/icons\/[a-z-]+\.svg$/, `${r.label}: t4-menu's own icon`);
    const svg = fs.readFileSync(path.join(__dirname, r.icon.replace("mods/t4-menu/", "")), "utf8");
    assert.deepEqual([...new Set(svg.match(/stroke-width="[^"]*"/g))], ['stroke-width="1.75"'], `${r.label}: at 1.75`);
  }
  assert.equal(row("Split down").icon, "mods/t4-menu/icons/panel-bottom.svg");
  assert.notEqual(row("Split down").icon, row("Split right").icon, "the two splits look apart");
  assert.deepEqual([row("Split right").hint, row("Split down").hint, row("Zoom pane").hint], [["⌘D"], ["⇧⌘D"], ["⇧⌘Enter"]], "keys as the layout writes them");
  assert.deepEqual(row("Copy address").hint, [], "no address on the right: only keys go there");
  keyReads = 0; m.render();
  assert.equal(keyReads, 1, "a draw reads the bindings once, not for each row");
  keyList = []; target = {};
}

// An agent's menu, the same from an Agents row or a pane's sub-agent list: what it can do now, read from the agent itself.
{
  const items = vm.runInContext("items", context), labels = () => JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: "t1" } }, null).map((it) => it[0])));
  const groups = () => JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: "t1" } }, null).map((it) => it[4])));
  const agent = (more = {}, labels = {}) => {
    agentList = [{ address: "t1", pane: "p1", tab: "b1", status: "done", focused: true, ...more }];
    terms = [{ address: "t1", state: "live", turn: 2, labels }];
  };
  for (const status of ["done", "working", "blocked", "idle"]) {
    agent({ status });
    assert.deepEqual(labels(), ["Pin", "Rename", "Copy address", "Close pane"], `${status}: the same items`);
  }
  assert.deepEqual(groups(), [1, 2, 2, 3], "state, then names and copies, then Close pane: a rule between");
  agent({ program: { key: "pi", name: "Pi", agent: true } }, { "pi.session": "x" });
  assert.ok(!labels().includes("Rename"), "Pi names the tab");
  agent();
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Pin"), [["t4-tabs.pin:t1", {}]]);
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Close pane"), [["t4-tabs.close-pane:p1"]], "its pane, asking first");
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Copy address"), [["clipboard", "t1"]]);
  state["t4.pins"] = ["t1"];
  assert.equal(labels()[0], "Unpin");
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Unpin"), [["t4-tabs.unpin:t1", {}]], "Unpin with its Undo");
  delete state["t4.pins"];
  // Continue on: a top-level Claude Code agent between turns, to each other machine whose core answers, and back.
  machineList = [{ name: null, layout: "ready" }, { name: "vps", layout: "ready" }, { name: "old", layout: "unavailable" }];
  agent({ app: "claude-code", space: "s1" });
  assert.deepEqual(labels(), ["Continue on vps", "Pin", "Rename", "Copy address", "Close pane"]);
  assert.deepEqual(groups().slice(0, 2), [0, 1], "a destination, before Pin");
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue on vps"), [["t4-tabs.continue:t1:vps"]]);
  for (const more of [{ status: "working" }, { status: "blocked" }, { app: "codex" }]) {
    agent({ app: "claude-code", space: "s1", ...more });
    assert.ok(!labels().some((l) => l.startsWith("Continue")), `not while ${JSON.stringify(more)}`);
  }
  agent({ app: "claude-code", space: "s1" });
  assert.equal(items({ tab: "pane", target: { pane: "p1", terminal: "t1" } }, null)[0][0], "Continue on vps", "its pane's menu too, for a hidden sidebar");
  spaceList.push({ id: "s2", machine: "vps", tabs: [] });
  agent({ app: "claude-code", space: "s2" });
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue on this computer"), [["t4-tabs.continue:t1:"]], "back from there");
  spaceList.pop();
  machineList = [{ name: null, layout: "ready" }];
  // Continue as chat: once the new-chat commands block floats in the layout, for an agent it takes, between turns, here.
  layoutDoc = { floating: [{ id: "new-chat-commands", content: { mod: "new-chat", props: { role: "commands" } } }] };
  for (const app of ["claude-code", "codex", "pi", "antigravity", "omp"]) {
    agent({ app, space: "s1" });
    assert.equal(labels()[0], "Continue as chat", app);
  }
  assert.deepEqual(groups()[0], 0, "a destination");
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue as chat"), [["new-chat.continue:t1"]]);
  assert.equal(items({ tab: "pane", target: { pane: "p1", terminal: "t1" } }, null)[0][0], "Continue as chat", "its pane's menu too");
  machineList = [{ name: null, layout: "ready" }, { name: "vps", layout: "ready" }];
  agent({ app: "claude-code", space: "s1" });
  assert.deepEqual(labels().slice(0, 2), ["Continue on vps", "Continue as chat"]);
  machineList = [{ name: null, layout: "ready" }];
  spaceList.push({ id: "s2", machine: "vps", tabs: [] });
  for (const more of [{ status: "working" }, { status: "blocked" }, { app: "devin" }, { space: "s2" }]) {
    agent({ app: "pi", space: "s1", ...more });
    assert.ok(!labels().includes("Continue as chat"), `not ${JSON.stringify(more)}`);
  }
  spaceList.pop();
  agent({ app: "pi", space: "s1" });
  terms[0].parent = "t0";
  assert.ok(!labels().includes("Continue as chat"), "not one with a parent, ended or not");
  agent({ app: "pi", space: "s1" }, { "herdr-chat.chat": "c-1" });
  assert.ok(!labels().includes("Continue as chat"), "not a chat already");
  // t4-chat's commands block takes it once it floats, with the agent's chat id.
  layoutDoc.floating.push({ id: "t4-chat-commands", content: { mod: "t4-chat", props: { role: "commands" } } });
  agent({ app: "antigravity", space: "s1" });
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue as chat"), [["t4-chat.continue:agy:t1"]]);
  layoutDoc = {};
  agent({ app: "pi", space: "s1" });
  assert.ok(!labels().includes("Continue as chat"), "not without the chat");
  // A chat: its chat pane is the agent's pane, its host's hidden one beside it.
  agent({ pane: "ph" }, { "herdr-chat.chat": "c-1" });
  paneList.push({ pane: "pc", tab: "b1", terminal: null, mod: "chat" }, { pane: "ph", tab: "b1", terminal: "t1" });
  paneList.splice(0, 1);
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Close pane"), [["t4-tabs.close-pane:pc"]], "its chat pane, not the hidden one");
  assert.deepEqual(JSON.parse(JSON.stringify(items({ tab: "pane", target: { pane: "pc", terminal: "t1" } }, null).map((it) => it[0]))),
    ["Continue as terminal", "Split right", "Split down", "Zoom pane", "Copy address", "Close pane"], "a chat's header: no right-clicks to send");
  // And back: Continue as terminal, between turns, in both menus, with or without the new-chat block; never Continue as chat or on.
  machineList = [{ name: null, layout: "ready" }, { name: "vps", layout: "ready" }];
  agentList[0].app = "claude-code";
  assert.deepEqual(labels().filter((l) => l.startsWith("Continue")), ["Continue as terminal"]);
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue as terminal"), [["chat.to-terminal:c-1"]]);
  assert.equal(items({ tab: "pane", target: { pane: "pc", terminal: "t1" } }, null)[0][0], "Continue as terminal", "its pane's menu too");
  // A t4-chat's: no agent of Herdr's, only the record its pane publishes, its word there.
  const herdrAgents = agentList;
  agentList = [];
  Object.assign(terms[0], { labels: { "t4-chat.chat": "c-2" } });
  paneList[0].mod = "t4-chat";
  state["t4-chat.chats"] = { pc: { tab: "b1", host: "t1", status: "idle", agent: "claude" } };
  assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Continue as terminal"), [["t4-chat.to-terminal:c-2"]]);
  state["t4-chat.chats"].pc.status = "working";
  assert.ok(!labels().includes("Continue as terminal"), "not while it works");
  delete state["t4-chat.chats"];
  agentList = herdrAgents;
  Object.assign(terms[0], { labels: { "herdr-chat.chat": "c-1" } });
  paneList[0].mod = "chat";
  agentList[0].status = "working";
  assert.ok(!labels().includes("Continue as terminal"), "not while it works");
  machineList = [{ name: null, layout: "ready" }];
  layoutDoc = {};
  paneList = [{ pane: "p1", tab: "b1", terminal: "t1", cwd: "/work/s1" }];
  agent();
  // A sub-agent kept in the tab beside its parent: no pin or rename of its own, and it can go back.
  agentList = [{ address: "t1", pane: "p1", tab: "b1", status: "working" }, { address: "t2", pane: "p2", tab: "b1", status: "done", focused: true }];
  paneList.push({ pane: "p2", tab: "b1", terminal: "t2" });
  terms = [{ address: "t1", name: "lead", state: "live", status: "working", labels: {} }, { address: "t2", parent: "t1", state: "live", status: "done", labels: {} }];
  assert.deepEqual(JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: "t2" } }, null).map((it) => it[0]))), ["Copy address", "Send back to lead", "Close pane"]);
  paneList.pop();
  // One with no pane (a sub-agent the parent still holds): only its address.
  terms = [{ address: "t1", state: "live", status: "working", labels: {} }, { address: "t3", parent: "t1", state: "live", status: "done", labels: {} }];
  assert.deepEqual(JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: "t3" } }, null).map((it) => it[0]))), ["Copy address", "Send back to t1"]);
  // One started as a t4-chat (chat-host run): it opens as a chat, working or not, until a pane shows it.
  Object.assign(terms[1], { status: "working", labels: { "t4-chat.chat": "c-5", "t4-chat.role": "subagent", "t4-chat.agent": "claude" } });
  const t3 = () => JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: "t3" } }, null).map((it) => it[0])));
  assert.deepEqual(t3(), ["Open as chat", "Copy address", "Send back to t1"]);
  assert.deepEqual(choose({ tab: "agent", target: { address: "t3" } }, "Open as chat"), [["t4-chat.open:t3"]]);
  paneList.push({ pane: "pc", tab: "b1", terminal: null, mod: "t4-chat" });
  state["t4-chat.chats"] = { pc: { tab: "b1", host: "t3" } };
  assert.ok(!t3().includes("Open as chat"), "a pane shows it");
  delete state["t4-chat.chats"]; paneList.pop();
  terms[1].state = "exited";
  assert.ok(!t3().includes("Open as chat"), "not once it ended");
  terms = [{ address: "t1", labels: {} }]; agentList = [];

  // Rename / Rename tab rules aligned with shared/name.js.
  {
    const pi = { key: "pi", name: "Pi", agent: true };
    const codex = { key: "codex", name: "Codex", agent: true };
    const zsh = { key: "shell", name: "zsh", shell: true };
    const labelsFor = (addr) => JSON.parse(JSON.stringify(items({ tab: "agent", target: { address: addr } }, null).map((it) => it[0])));
    const hasRename = (addr) => labelsFor(addr).some((l) => l === "Rename" || l === "Rename tab");

    // Non-Pi agent (e.g. codex) with leftover pi.session still offers Rename.
    agentList = [{ address: "t1", pane: "p1", tab: "b1", status: "done", program: codex }];
    terms = [{ address: "t1", state: "live", status: "done", program: codex, labels: { "pi.session": "old" } }];
    assert.ok(labelsFor("t1").includes("Rename"), "non-Pi agent with leftover pi.session still offers Rename");

    // One top-level agent plus a non-agent shell in the same tab: still Rename.
    terms.push({ address: "t-sh", state: "live", status: null, program: zsh, labels: {} });
    paneList.push({ pane: "p-sh", tab: "b1", terminal: "t-sh" });
    assert.ok(labelsFor("t1").includes("Rename"), "a non-agent shell beside the agent keeps Rename");
    assert.ok(!labelsFor("t1").includes("Rename tab"));
    paneList.pop();

    // Two top-level agents in the same tab (e.g. two unnamed Pis): both show "Rename tab" targeting the same tab.
    agentList = [
      { address: "t1", pane: "p1", tab: "b1", status: "done", program: pi },
      { address: "t2", pane: "p2", tab: "b1", status: "idle", program: pi },
    ];
    terms = [
      { address: "t1", state: "live", status: "done", program: pi, labels: {} },
      { address: "t2", state: "live", status: "idle", program: pi, labels: {} },
    ];
    paneList.push({ pane: "p2", tab: "b1", terminal: "t2" });
    assert.ok(labelsFor("t1").includes("Rename tab") && !labelsFor("t1").includes("Rename"), "first split peer offers Rename tab");
    assert.ok(labelsFor("t2").includes("Rename tab") && !labelsFor("t2").includes("Rename"), "second split peer offers Rename tab");
    assert.deepEqual(choose({ tab: "agent", target: { address: "t1" } }, "Rename tab"), [["tab.rename", { id: "b1" }]]);
    assert.deepEqual(choose({ tab: "agent", target: { address: "t2" } }, "Rename tab"), [["tab.rename", { id: "b1" }]]);
    assert.equal(vm.runInContext("menuIcon", context)("tab.rename", "Rename tab", { id: "b1" }), "mods/t4-menu/icons/square-pen.svg", "Rename tab keeps the rename icon");

    // One Pi with pi.session and one without in the same tab: former hides rename, latter shows Rename tab.
    terms[0].labels["pi.session"] = "Fix login";
    assert.ok(!hasRename("t1"), "Pi with pi.session hides Rename / Rename tab");
    assert.ok(labelsFor("t2").includes("Rename tab"), "split peer without session still offers Rename tab");
    delete terms[0].labels["pi.session"];

    // Sub-agent in its own separate tab still hides Rename / Rename tab.
    agentList = [
      { address: "t1", pane: "p1", tab: "b1", status: "working", program: pi },
      { address: "t2", pane: "p2", tab: "b2", status: "done", program: pi },
    ];
    terms = [
      { address: "t1", state: "live", status: "working", program: pi, labels: {} },
      { address: "t2", parent: "t1", state: "live", status: "done", program: pi, labels: {} },
    ];
    assert.ok(!hasRename("t2"), "sub-agent in its own tab hides Rename");

    // Agent spawned from a live non-agent shell is top-level: offers Rename when alone, Rename tab when paired.
    agentList = [{ address: "t2", pane: "p2", tab: "b1", status: "done", program: pi }];
    terms = [
      { address: "t-sh", state: "live", status: null, program: zsh, labels: {} },
      { address: "t2", parent: "t-sh", state: "live", status: "done", program: pi, labels: {} },
    ];
    assert.ok(labelsFor("t2").includes("Rename"), "shell-spawned agent alone in a tab offers Rename");
    agentList.push({ address: "t1", pane: "p1", tab: "b1", status: "idle", program: pi });
    terms.push({ address: "t1", state: "live", status: "idle", program: pi, labels: {} });
    assert.ok(labelsFor("t2").includes("Rename tab"), "shell-spawned agent sharing a tab offers Rename tab");

    // Grandchild whose root exited but middle pane-less parent is a live sub-agent: stays a sub-agent, hides Rename.
    agentList = [{ address: "t2", pane: "p2", tab: "b2", status: "done", program: pi }];
    terms = [
      { address: "t0", state: "exited", status: "idle", program: pi, labels: {} },
      { address: "t1", parent: "t0", state: "live", status: "working", program: pi, labels: {} },
      { address: "t2", parent: "t1", state: "live", status: "done", program: pi, labels: {} },
    ];
    assert.ok(!hasRename("t2"), "grandchild under a live pane-less sub-agent hides Rename");

    paneList.pop();
    terms = [{ address: "t1", labels: {} }];
    agentList = [];
  }
  terms = [{ address: "t1", labels: {} }]; agentList = [];
}

// A space's, a checkout's and a machine's.
{
  const items = vm.runInContext("items", context), labels = (p, git = null) => JSON.parse(JSON.stringify(items(p, git).map((it) => it[0])));
  assert.deepEqual(labels({ tab: "space", target: { id: "s1" } }), ["New tab", "Rename", "Copy path", "Close"]);
  assert.deepEqual(labels({ tab: "space", target: { id: "s1" } }, "linked"), ["New tab", "Rename", "Copy path", "New worktree", "Open worktree", "Remove worktree", "Close"]);
  assert.deepEqual(choose({ tab: "space", target: { id: "s1" } }, "Copy path"), [["clipboard", "/work/s1"]], "where it is now");
  assert.deepEqual(labels({ tab: "checkout", target: { folder: "/work/r", machine: null } }), ["Open", "Copy path"]);
  assert.deepEqual(choose({ tab: "checkout", target: { folder: "/work/r", machine: null } }, "Open"), [["space.new", { folder: "/work/r", machine: "" }]]);
  assert.deepEqual(labels({ tab: "machine", target: { machine: "vps", connected: true, connect: false } }), ["New space here"]);
  assert.deepEqual(choose({ tab: "machine", target: { machine: "vps", connected: false, connect: true } }, "Connect"), [["t4-spaces.reconnect:vps", {}]]);
  assert.deepEqual(labels({ tab: "global" }), [], "no menu for nothing in particular");
  // Drawn: a rule between groups only, and only Remove worktree in red.
  const m = new context.Menu();
  m.git = { folder: "/work/s1", machine: undefined, kind: "linked" };
  target = { tab: "space", target: { id: "s1" } };
  const tree = m.render(), rows = tree.items;
  assert.deepEqual(rows.map((r) => r.items.length), [1, 2, 1, 2, 1, 2, 1], "a rule before Rename, New worktree and Remove worktree");
  assert.deepEqual(rows.map((r) => r.items.at(-1).style.text_color), ["#fg", "#fg", "#fg", "#fg", "#fg", "#red", "#fg"]);
}

// New tab's key is cmd-t's only where that key acts, the space in view.
{
  keyList = [{ section: "global", action: "tab.new", keys: "cmd-t" }, { section: "layout:herdr-t4", action: "t4-tabs.new", keys: "cmd-t" }];
  const hint = (p) => vm.runInContext("items", context)(p, null).find((it) => it[0] === "New tab")[3];
  const menus = [{ tab: "space", target: { id: "s1" } }, { tab: "tab", target: { id: "b1", space: "s1" } }];
  assert.deepEqual(menus.map(hint), ["⌘T", "⌘T"]);
  spaceList[0].active = false;
  assert.deepEqual(menus.map(hint), ["", ""], "another space: cmd-t wouldn't open it there");
  spaceList[0].active = true; keyList = [];
}

// A tab's menu (New tab, Rename, Close), opened by a right-click, moves as every popup's list (shared/list.js).
{
  target = { tab: "tab", target: { id: "b1", space: "s1" } };
  const m = new context.Menu();
  m.init(target, cx);
  const lit = () => [0, 1, 2].filter((i) => rowAt(m.render(), i).style.bg === theme.selected);
  const key = (e) => { calls = []; find(m.render(), "menu").handlers.on_key_down(e, cx); return JSON.parse(JSON.stringify(calls)); };
  assert.deepEqual(lit(), [], "as T3's, nothing lit until a key or the pointer gets there");
  assert.deepEqual(key({ key: "enter" }), [], "so Enter runs nothing");
  // The pointer on Close lights Close alone, and Enter runs what's lit.
  rowAt(m.render(), 2).handlers.on_hover(true, cx);
  assert.deepEqual(lit(), [2], "one row lit, the pointer's");
  assert.equal(rowAt(m.render(), 2).style.hover, undefined, "no second light of its own");
  assert.deepEqual(key({ key: "enter" }), [["t4-tabs.close-tab:b1"]]);
  rowAt(m.render(), 2).handlers.on_hover(false, cx);
  assert.deepEqual(lit(), [], "leaving the row clears it");
  key({ key: "end" });
  assert.deepEqual(lit(), [2]);
  key({ key: "home" });
  assert.deepEqual(lit(), [0]);
  key({ key: "r", key_char: "r", modifiers: {} });
  assert.deepEqual(lit(), [1], "typing finds Rename");
  key({ key: "up" });
  assert.deepEqual(lit(), [0]);
}
// Live rows can change between the frame that received input and dispatch.
{
  const row = rowNamed;
  const key = (tree, name, eventCx = cx) => tree.handlers.on_key_down({ key: name }, eventCx);
  const open = (p = { tab: "agent", target: { address: "t1" }, overlay: "live-root" }) => {
    target = p;
    agentList = [{ address: "t1", pane: "p1", tab: "b1", status: "done" }];
    terms = [{ address: "t1", state: "live", labels: {} }];
    calls = []; closed = [];
    const m = new context.Menu(); m.init(target, cx);
    return m;
  };
  const clipboard = { ...cx, write_to_clipboard: (text) => calls.push(["clipboard", text]) };
  const trace = () => JSON.parse(JSON.stringify([closed, calls]));
  const copy = [["live-root"], [["clipboard", "t1"]]];

  let m = open(), tree = m.render();
  agentList[0].status = "working";
  row(tree, "Copy address").handlers.on_click({}, clipboard);
  const clickTrace = trace();

  m = open(); tree = m.render();
  key(tree, "end"); key(tree, "up"); // Copy address, the row before Close pane.
  agentList[0].status = "working";
  key(tree, "enter", clipboard);
  const enterTrace = trace();

  m = open(); tree = m.render();
  key(tree, "end"); key(tree, "up");
  agentList[0].status = "working";
  tree = m.render();
  const stillLit = row(tree, "Copy address").style.bg;
  key(tree, "enter", clipboard);
  const redrawTrace = trace();

  assert.deepEqual({ clickTrace, enterTrace, stillLit, redrawTrace }, { clickTrace: copy, enterTrace: copy, stillLit: theme.selected, redrawTrace: copy });
  agentList = []; terms = [{ address: "t1", labels: {} }];
}

// Its target gone before anything could be picked: an empty popup closes, with the menus it hangs off.
{
  target = { tab: "tab", target: { id: "gone", space: "s1" }, overlay: "empty-root" };
  calls = []; closed = [];
  const m = new context.Menu(); m.init(target, cx);
  m.render(cx);
  assert.deepEqual(closed, [], "not while it's being drawn");
  elapse(0);
  assert.deepEqual(closed, ["empty-root"], "an empty menu closes itself");
  m.render(cx); elapse(0);
  assert.deepEqual(closed, ["empty-root"], "once");
}

// Space checkout detection runs one lock-free git rev-parse and rejects non-2-line or failing output.
(async () => {
  const checkout = vm.runInContext("checkout", context);
  const was = context.exec;
  const asked = [];
  let reply = () => ({ code: 0, stdout: "" });
  context.exec = async (cmd, args, opts) => { asked.push([cmd, args, opts]); return reply(cmd, args, opts); };
  try {
    reply = () => ({ code: 0, stdout: "/work/repo\n/work/repo/.git\n" });
    assert.equal(await checkout("/work/repo", "vps"), "main");
    assert.deepEqual(JSON.parse(JSON.stringify(asked.splice(0))), [
      ["git", ["--no-optional-locks", "-c", "core.fsmonitor=false", "rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"], { cwd: "/work/repo", on: "vps" }],
    ]);
    reply = () => ({ code: 0, stdout: "/work/wt\n/work/repo/.git\n" });
    assert.equal(await checkout("/work/wt", null), "linked");
    for (const bad of [
      { code: 128, stdout: "/work/repo\n/work/repo/.git\n" },
      { code: 0, stdout: "" },
      { code: 0, stdout: "/work/repo\n" },
      { code: 0, stdout: "\n/work/repo/.git\n" },
      { code: 0, stdout: "/work/repo\n\n/work/repo/.git\n" },
      { code: 0, stdout: "/work/repo\n/work/repo/.git\nextra\n" },
    ]) {
      reply = () => bad;
      assert.equal(await checkout("/work/repo", null), null, `reject bad rev-parse output: ${JSON.stringify(bad)}`);
    }
  } finally {
    context.exec = was;
  }
  console.log("ok menu");
})().catch((e) => { console.error(e); process.exit(1); });
