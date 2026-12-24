const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const kit = require("./check-kit.js"), { plain } = kit;
const read = file => fs.readFileSync(path.join(__dirname, file), "utf8");
const source = kit.bundle(read, "navigation.js");
const flush = () => new Promise(setImmediate);
const closeAnswer = overlay => overlay.props.command.name.slice("t4-tabs.".length);

// Replay with the strip first or with keys on both sides of the strip.
let twice = false;
// A fake Herdr core: tests change platform facts, advance time, and observe commands and labels.
function fixture() {
  const program = { key: "pi", name: "Pi", agent: true, tint: true, icon: "icons/pi.svg" };
  const tabs = ["local task", "second task", "remote task"].map((name, i) => ({ id: `b${i}`, name, named: true }));
  const spaces = tabs.map((tab, i) => ({ id: `s${i}`, name: `project ${i}`, active: i === 0, folder: `/work/p${i}`, machine: i === 2 ? "vps" : null, tabs: [tab] }));
  const agents = [0, 2].map(i => ({ address: i === 2 ? "vps/t2" : "t0", pane: `p${i}`, space: `s${i}`, space_name: spaces[i].name, tab: `b${i}`, title: tabs[i].name, program, focused: i === 0, status: i === 0 ? "working" : "blocked" }));
  const terminals = agents.map(a => ({ ...a, state: "live" }));
  const panes = agents.map(a => ({ ...a, terminal: a.address, cwd: `/work/${a.space}` }));
  const machines = [{ name: null, layout: "ready" }, { name: "vps", layout: "ready" }];
  const slots = { sidebar: { id: "sidebar" } }, state = {}, shown = { agent: "child" };
  const calls = [], labelled = [], overlays = [], closed = [], notifications = [], timers = [], events = [];
  let now = 1000000, hcAnswer = () => ({ code: 0 });
  const cx = { notify() {}, timer: { after(ms, fn) { const t = { ms, fn }; timers.push(t); return t; } } };
  const core = {
    checking: () => false,
    spaces: () => spaces, agents: () => agents, terminals: () => [...terminals], panes: () => [...panes], machines: () => machines,
    focused: () => shown, shared: key => state[key], setShared: (key, value) => { state[key] = value; },
    layout: () => ({ children: Object.values(slots) }), home: () => "/home/test", window: () => ({ active: true }),
    run: (name, args) => calls.push([name, plain(args ?? {})]),
    exec: async () => ({ code: 0, stdout: "", stderr: "" }),
    folderExists: async () => true,
    knownAgents: async ({ on }) => [{ name: "Claude Code", run: ["claude"], installed: true }, { name: "Pi", run: ["pi"], installed: on === "vps" }],
    hc: args => { labelled.push([...args]); return Promise.resolve(hcAnswer(args)); },
    notify: n => notifications.push(n),
    openOverlay: spec => { events.push("open"); overlays.push(spec); return overlays.length; },
    closeOverlay: id => { events.push("close"); closed.push(id); },
  };
  const scope = vm.createContext({ ...core, Date: { now: () => now } });
  vm.runInContext(source, scope, { filename: "navigation.js" });
  Object.assign(core, vm.runInContext("({ namer, programOf, focusAgent, focusPane, writeLabel })", scope));
  return { ...core, terminals: () => terminals, panes: () => panes, cx, slots, state, shown, calls, labelled, overlays, closed, notifications, timers, events,
    navigation: (over = {}) => {
      const view = scope.navigation({ ...core, ...over }), frame = view.frame;
      if (twice) view.frame = () => { view.advance(); const model = frame(); view.advance(); return model; };
      return view;
    },
    answerHc: fn => { hcAnswer = fn; }, advance: ms => { now += ms; },
    async tick() { assert.equal(timers.at(-1).ms, 25); timers.at(-1).fn(); await flush(); },
  };
}

function checkBookmarks() {
  const f = fixture(), view = f.navigation();
  f.state["t4-tabs.home"] = "known-home";
  f.spaces().push(
    { id: "known-home", machine: null, name: "My Home", named: true, folder: "/home/test", tabs: [] },
    { id: "named-home", machine: null, name: "Home\u200b", named: true, folder: "/private/home", tabs: [] },
    { id: "unnamed-home-folder", machine: null, name: "~", folder: "/home/test", tabs: [] });
  f.navigation({ checking: () => true }).advance();
  const saved = () => f.state["t4.projects"];
  assert.equal(saved(), undefined, "checking leaves bookmarks alone");
  f.navigation().frame();
  assert.equal(saved(), undefined, "the strip's frame leaves bookmarks to the keys block, which draws in the same frame");

  view.advance();
  const first = saved();
  assert.deepEqual(plain(first ?? null), [
    { machine: null, folder: "/work/p0", name: "project 0" },
    { machine: null, folder: "/work/p1", name: "project 1" },
    { machine: "vps", folder: "/work/p2", name: "project 2" },
  ], "record open projects, excluding Home and the unnamed local home folder");
  view.advance();
  assert.equal(saved(), first, "an unchanged observation does not rewrite bookmarks");

  f.spaces()[0].active = false;
  f.spaces()[2].active = true;
  f.spaces().push({ id: "new", machine: null, folder: "/work/new", name: "new", tabs: [] });
  view.advance();
  assert.deepEqual(saved().map(p => p.folder).join(","), "/work/p2,/work/new,/work/p0,/work/p1");
  Object.assign(f.spaces()[0], { name: "renamed", named: true });
  view.advance();
  assert.deepEqual(plain(saved()[2]), { machine: null, folder: "/work/p0", name: "renamed", named: true });
  f.spaces().splice(0, 1);
  view.advance();
  assert.equal(saved()[2].name, "renamed", "closing a space preserves its bookmark");
}

function cleanupFixture() {
  const f = fixture(), [current, drained, mixed] = f.spaces();
  current.tabs[0].active = true;
  f.state["t4-tabs.home"] = "known-home";
  const home = { id: "known-home", machine: null, tabs: [{ id: "home-id" }] };
  const namedHome = { id: "named-home", machine: null, named: true, name: "Home\u200b", tabs: [{ id: "home-name" }] };
  const shell = (pane, tab, extra) => {
    const p = { pane, tab, terminal: pane + "-term", ...extra };
    f.panes().push(p);
    return p;
  };
  const agent = (pane, tab) => {
    const p = shell(pane, tab, { program: f.agents()[0].program });
    const a = { pane, tab, address: p.terminal, status: "idle", program: p.program };
    f.agents().push(a);
    f.terminals().push({ ...a, state: "live", turn: 2, labels: {} });
    return { p, a };
  };
  drained.tabs.push({ id: "drained-shell-tab" });
  mixed.tabs.push({ id: "mixed-shell-tab" }, { id: "quiet-shell-tab" });
  f.spaces().push(home, namedHome);
  // project 1's agent: its space is at work, so its programs are in use.
  const idleAgent = agent("idle-agent", "b1");
  const idle = shell("drained-shell", "drained-shell-tab");
  const split = shell("split-shell", "mixed-shell-tab");
  const quiet = shell("quiet", "quiet-shell-tab");
  shell("active-shell", "b0");
  shell("known-home-shell", "home-id");
  shell("named-home-shell", "home-name");
  shell("vite", "mixed-shell-tab");
  shell("unresponsive", "mixed-shell-tab");
  shell("agent-starting", "mixed-shell-tab", { program: f.agents()[0].program });
  const parent = shell("shell-with-child", "mixed-shell-tab");
  agent("mixed-agent", "mixed-shell-tab");
  f.terminals().push({ address: "shell-child", parent: parent.terminal, state: "live", status: "idle" });
  const prompt = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 1, name: "zsh" } }) };
  const busy = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 2, name: "vite" } }) };
  const answers = new Map([["vite-term", busy], ["unresponsive-term", { code: 1, stdout: "" }]]);
  const response = ([_cmd, addr]) => answers.get(addr) ?? prompt;
  f.answerHc(response);
  return { f, idleAgent, idle, split, quiet, busy, answers, response };
}

async function checkCleanup() {
  {
    const { f } = cleanupFixture(), view = f.navigation();
    const say = command => view.handle(command, f.cx);
    await say("cleanup");
    assert.equal(f.overlays.length, 1, "ask before closing any terminal");
    const dialog = f.overlays[0];
    assert.equal(dialog.mod, "t4-actions");
    assert.equal(dialog.kind, "dialog");
    // Clean up: idle shells; each program still running where no agent is at work, a card with its process. Agents are never in it.
    assert.deepEqual(plain(dialog.props), {
      actions: "clean-up",
      shells: [
        { pane: "drained-shell", terminal: "drained-shell-term", name: "zsh", space: "project 1", spaceId: "s1", machine: null, program: null },
        { pane: "split-shell", terminal: "split-shell-term", name: "zsh", space: "project 2", spaceId: "s2", machine: "vps", program: null },
        { pane: "quiet", terminal: "quiet-term", name: "zsh", space: "project 2", spaceId: "s2", machine: "vps", program: null },
      ],
      // project 1 and 2 have agents: their programs are in use, not left behind.
      cards: [],
      command: { name: "t4-tabs.cleanup-now:1" },
    });
    assert.deepEqual(f.calls, [], "the scan leaves all panes open");
    assert.deepEqual(f.labelled.map(args => args[1]).sort(),
      ["drained-shell-term", "quiet-term", "split-shell-term", "unresponsive-term", "vite-term"]);
    await say("cleanup");
    const replaced = closeAnswer(f.overlays[1]);
    await say("close-pane:vite");
    await say(replaced);
    assert.deepEqual(f.calls, [], "a manual close replaces the cleanup answer");
    await say("cleanup");
    assert.deepEqual(f.closed, [1, 2, 3], "cleanup and manual close replace the prior dialog");
    assert.deepEqual(f.events, ["open", "close", "open", "close", "open", "close", "open"]);
    await say(closeAnswer(dialog));
    await say(replaced);
    assert.deepEqual(f.calls, [], "a replaced cleanup answer cannot close anything");
    const latest = closeAnswer(f.overlays.at(-1));
    await say(latest);
    assert.deepEqual(f.calls, [
      ["tab.close", { id: "drained-shell-tab", confirmed: true }],
      ["pane.close", { pane: "split-shell" }],
      ["tab.close", { id: "quiet-shell-tab", confirmed: true }],
    ], "close full tabs outright, keep the busy split, and leave no replacement shell");
    await say(latest);
    assert.equal(f.calls.length, 3, "an answer can only be applied once");
  }
  {
    const { f, idle, split, quiet, answers, busy } = cleanupFixture(), view = f.navigation();
    await view.handle("cleanup", f.cx);
    answers.set(split.terminal, busy);
    idle.terminal = "replacement";
    f.shown.tab = quiet.tab;
    await view.handle(closeAnswer(f.overlays[0]), f.cx);
    assert.deepEqual(f.calls, [], "spare busy, replaced and newly viewed panes");
  }
  {
    const { f, idle, quiet, response } = cleanupFixture();
    let finish;
    const view = f.navigation({
      hc: args => finish && args[1] === idle.terminal ? new Promise(resolve => finish = () => resolve(response(args))) : Promise.resolve(response(args)),
    });
    await view.handle("cleanup", f.cx);
    finish = () => {};
    const confirmation = view.handle(closeAnswer(f.overlays[0]), f.cx);
    f.shown.tab = idle.tab;
    f.panes().push({ pane: "new-mod", tab: quiet.tab, mod: "review" });
    finish();
    await confirmation;
    assert.deepEqual(f.calls, [["pane.close", { pane: "split-shell" }], ["pane.close", { pane: "quiet" }]],
      "check focus and tab membership again after slow shell probes");
  }
  {
    const f = fixture(), view = f.navigation();
    await view.handle("cleanup", f.cx);
    assert.deepEqual([f.calls, f.overlays], [[], []], "close nothing and ask nothing with no eligible panes");
    assert.deepEqual(plain(f.notifications), [{ title: "Nothing to clean up", body: "No idle or left-behind terminals outside this tab.", level: "info" }],
      "a press with nothing in Clean up says so");
  }
  {
    const { f, idle, split, quiet, answers, busy } = cleanupFixture(), view = f.navigation();
    for (const p of [idle, split, quiet]) answers.set(p.terminal, busy);
    await view.handle("cleanup", f.cx);
    assert.deepEqual([f.calls, f.overlays], [[], []], "programs in spaces whose agents still work aren't in Clean up");
    assert.equal(f.notifications[0]?.title, "Nothing to clean up");
  }
  {
    // A program is left behind once no agent in its space is active, and never in the space you're in.
    const { f, answers, busy } = cleanupFixture(), view = f.navigation();
    const [current] = f.spaces();
    f.spaces().push({ id: "s3", name: "project 3", machine: null, folder: "/work/p3", tabs: [{ id: "left-tab" }] });
    current.tabs.push({ id: "here-tab" });
    for (const [pane, tab] of [["leftover", "left-tab"], ["here-prog", "here-tab"]]) {
      f.panes().push({ pane, tab, terminal: pane + "-term" });
      answers.set(pane + "-term", busy);
    }
    // The space you're in, even with its agent gone.
    f.agents().splice(0, 1);
    await view.handle("cleanup", f.cx);
    assert.deepEqual(plain(f.overlays[0].props).cards,
      [{ pane: "leftover", name: "vite", space: "project 3", spaceId: "s3", machine: null, program: null, process: "vite" }]);
  }
  {
    // A card's × stops its program at once: Clean up already asked. Alone in its tab, the tab goes with it.
    const { f } = cleanupFixture(), view = f.navigation();
    await view.handle("stop-pane:vite", f.cx);
    await view.handle("stop-pane:quiet", f.cx);
    await view.handle("stop-pane:gone", f.cx);
    assert.deepEqual(f.calls, [["pane.close", { pane: "vite" }], ["tab.close", { id: "quiet-shell-tab", confirmed: true }]]);
    assert.deepEqual(f.overlays, [], "no confirmation");
    f.calls.length = 0;
    await view.handle("go-pane:vite", f.cx);
    assert.deepEqual(f.calls, [["pane.focus", { pane: "vite" }]], "a card goes to its pane");
  }
  {
    // Orphaned/recovered agents whose parent exited or is missing act as top-level: their spaces are at work.
    const f = fixture(), view = f.navigation();
    const program = f.agents()[0].program;
    const busy = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 2, name: "vite" } }) };
    f.answerHc(() => busy);
    f.spaces()[0].tabs[0].active = true;
    f.spaces().push(
      { id: "s-orphan-exited", name: "orphan exited", machine: null, folder: "/work/oe", tabs: [{ id: "oe-agent" }, { id: "oe-prog" }] },
      { id: "s-orphan-missing", name: "orphan missing", machine: null, folder: "/work/om", tabs: [{ id: "om-agent" }, { id: "om-prog" }] },
    );
    f.terminals().push({ address: "dead-parent", state: "exited", status: "idle", program });
    f.panes().push({ pane: "p-oe", tab: "oe-agent", terminal: "t-oe", program }, { pane: "p-oe-vite", tab: "oe-prog", terminal: "t-oe-vite" });
    f.agents().push({ pane: "p-oe", tab: "oe-agent", address: "t-oe", status: "idle", program });
    f.terminals().push({ address: "t-oe", parent: "dead-parent", state: "live", status: "idle", turn: 2, labels: {}, program });
    f.panes().push({ pane: "p-om", tab: "om-agent", terminal: "t-om", program }, { pane: "p-om-vite", tab: "om-prog", terminal: "t-om-vite" });
    f.agents().push({ pane: "p-om", tab: "om-agent", address: "t-om", status: "working", program });
    f.terminals().push({ address: "t-om", parent: "gone-parent", state: "live", status: "working", turn: 1, labels: {}, program });

    await view.handle("cleanup", f.cx);
    assert.deepEqual(f.overlays, [], "orphaned agents protect their spaces' running programs");
    assert.equal(f.notifications[0]?.title, "Nothing to clean up");
  }
  {
    // A starting non-sub-agent (not yet in agents()) protects its space from Left behind and is never probed as a shell.
    const f = fixture(), view = f.navigation();
    const program = f.agents()[0].program;
    const busy = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 2, name: "vite" } }) };
    f.answerHc(() => busy);
    f.spaces()[0].tabs[0].active = true;
    f.spaces().push(
      { id: "s-start-prog", name: "starting program", machine: null, folder: "/work/sp", tabs: [{ id: "sp-ag" }, { id: "sp-vite" }] },
      { id: "s-start-status", name: "starting status", machine: null, folder: "/work/ss", tabs: [{ id: "ss-ag" }, { id: "ss-vite" }] },
      { id: "s-idle", name: "no agent", machine: null, folder: "/work/us", tabs: [{ id: "us-vite" }] },
    );
    // Starting agent identified by program.agent (no terminal status yet).
    f.panes().push({ pane: "p-sp-ag", tab: "sp-ag", terminal: "t-sp-ag", program }, { pane: "p-sp-vite", tab: "sp-vite", terminal: "t-sp-vite" });
    f.terminals().push({ address: "t-sp-ag", state: "live", program });
    // Starting agent identified by k.status != null (no program.agent yet).
    f.panes().push({ pane: "p-ss-ag", tab: "ss-ag", terminal: "t-ss-ag" }, { pane: "p-ss-vite", tab: "ss-vite", terminal: "t-ss-vite" });
    f.terminals().push({ address: "t-ss-ag", state: "live", status: "working", turn: 1, labels: {} });
    // A space with no agent at all: its program is left behind.
    f.panes().push({ pane: "p-us-vite", tab: "us-vite", terminal: "t-us-vite" });

    await view.handle("cleanup", f.cx);
    assert.deepEqual(plain(f.overlays[0].props).cards.map(c => c.pane), ["p-us-vite"], "starting agents protect their spaces");
    assert.ok(!f.labelled.some(args => ["t-sp-ag", "t-ss-ag"].includes(args[1])), "agent terminals are not probed as shells");
  }
  {
    // Row naming: lone pane in a named tab keeps tab.name; unnamed non-agent falls back to fg.process over raw terminal address,
    // while preserving real titles and program names.
    const f = fixture(), view = f.navigation();
    const prompt = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 1, name: "zsh" } }) };
    const node = { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 2, name: "node" } }) };
    const lazygitProg = { key: "lazygit", name: "lazygit", agent: false };
    const answers = new Map([
      ["t-dev", node], ["t-split-a", node], ["t-split-b", prompt], ["t-titled", node],
      ["t-prog", node], ["t-unresp", { code: 1, stdout: "" }],
    ]);
    f.answerHc(([_cmd, addr]) => answers.get(addr) ?? prompt);
    f.spaces()[0].tabs[0].active = true;
    f.spaces().push({
      id: "s-names", name: "names", machine: null, folder: "/work/n", tabs: [
        { id: "tab-dev", name: "Dev server", named: true },
        { id: "tab-scratch", name: "Scratch", named: true },
        { id: "tab-split", name: "Split tab", named: true },
        { id: "tab-titled" },
        { id: "tab-prog" },
        { id: "tab-unresp" },
      ],
    });
    f.panes().push(
      { pane: "p-dev", tab: "tab-dev", terminal: "t-dev" },
      { pane: "p-scratch", tab: "tab-scratch", terminal: "t-scratch" },
      { pane: "p-split-a", tab: "tab-split", terminal: "t-split-a" },
      { pane: "p-split-b", tab: "tab-split", terminal: "t-split-b" },
      { pane: "p-titled", tab: "tab-titled", terminal: "t-titled", title: "Build watcher" },
      { pane: "p-prog", tab: "tab-prog", terminal: "t-prog", program: lazygitProg },
      { pane: "p-unresp", tab: "tab-unresp", terminal: "t-unresp" },
    );
    await view.handle("cleanup", f.cx);
    const props = plain(f.overlays[0].props);
    assert.deepEqual(Object.fromEntries(props.shells.map(r => [r.pane, r.name])), {
      "p-scratch": "Scratch",
      "p-split-b": "zsh",
    }, "lone named shell tab keeps tab.name; split falls back to fg.process");
    assert.deepEqual(Object.fromEntries(props.cards.map(c => [c.pane, c.name])), {
      "p-dev": "Dev server",
      "p-split-a": "node",
      "p-titled": "Build watcher",
      "p-prog": "lazygit",
      "p-unresp": "t-unresp",
    }, "lone named Action tab keeps tab.name; unnamed preserves title/program, falls back to fg.process, else terminal address");
  }
  {
    // Concurrent cleanup triggers: latest-wins serial guard drops stale slow scans so they don't open or overwrite dialogs.
    const { f, idle, response } = cleanupFixture();
    const gates = [];
    const view = f.navigation({
      hc: args => args[1] === idle.terminal
        ? new Promise(resolve => gates.push(() => resolve(response(args))))
        : Promise.resolve(response(args)),
    });
    const first = view.handle("cleanup", f.cx);
    await flush();
    const second = view.handle("cleanup", f.cx);
    await flush();
    assert.equal(gates.length, 2, "two scans in flight");
    // Second finishes first, then stale first finishes after: only the second opens a dialog.
    gates[1]();
    await second;
    assert.equal(f.overlays.length, 1, "latest scan opens its dialog");
    gates[0]();
    await first;
    assert.equal(f.overlays.length, 1, "stale scan finishing later does not open a second dialog");
    assert.equal(f.notifications.length, 0);
  }
  {
    // Scoped cleanup: :pane:<pane> and the bare serial share one serial, recheck targets, keep remaining targets alive,
    // and only close a tab when every pane in it is in the confirmed subset.
    const { f } = cleanupFixture(), view = f.navigation();
    // An idle shell beside the agent in tab b1: it closes with pane.close, never taking the agent's tab.
    f.panes().push({ pane: "b1-shell", tab: "b1", terminal: "b1-shell-term" });
    await view.handle("cleanup", f.cx);
    const cmd = closeAnswer(f.overlays[0]);
    await view.handle(`${cmd}:pane:quiet`, f.cx);
    assert.deepEqual(f.calls.splice(0), [["tab.close", { id: "quiet-shell-tab", confirmed: true }]], ":pane closes a lone pane's tab");
    await view.handle(`${cmd}:pane:quiet`, f.cx);
    assert.deepEqual(f.calls, [], "same pane cannot close twice");
    await view.handle(`${cmd}:pane:split-shell`, f.cx);
    assert.deepEqual(f.calls.splice(0), [["pane.close", { pane: "split-shell" }]], ":pane closes a split pane alone");
    await view.handle(cmd, f.cx);
    assert.deepEqual(f.calls.splice(0), [
      ["pane.close", { pane: "b1-shell" }],
      ["tab.close", { id: "drained-shell-tab", confirmed: true }],
    ], "the serial closes what's left and clears cleanupAnswer");
    await view.handle(cmd, f.cx);
    await view.handle(`${cmd}:all`, f.cx);
    assert.deepEqual(f.calls, [], "exhausted cleanupAnswer does nothing");
  }
  {
    // :all closes what's left; :pane rechecks through scanCleanup (spares newly busy panes), and stale serials or replaced
    // dialogs reject all scoped commands.
    const { f, split, quiet, answers, busy } = cleanupFixture(), view = f.navigation();
    await view.handle("cleanup", f.cx);
    const stale = closeAnswer(f.overlays[0]);
    await view.handle("cleanup", f.cx);
    const current = closeAnswer(f.overlays[1]);
    for (const suffix of ["", ":all", ":pane:quiet"]) await view.handle(`${stale}${suffix}`, f.cx);
    assert.deepEqual(f.calls, [], "stale serial rejects every scoped cleanup command");
    answers.set(split.terminal, busy);
    await view.handle(`${current}:pane:split-shell`, f.cx);
    assert.deepEqual(f.calls, [], ":pane rechecks through scanCleanup and spares busy panes");
    await view.handle(`${current}:all`, f.cx);
    assert.deepEqual(f.calls.splice(0), [
      ["tab.close", { id: "drained-shell-tab", confirmed: true }],
      ["tab.close", { id: "quiet-shell-tab", confirmed: true }],
    ], ":all closes the remaining confirmed targets");
    assert.ok(quiet, "fixture quiet used");
  }
}

// The floating keys block, main.js over the real navigation; the returned function sends it a command as nextCommand delivers one.
function keysBlock(f, over = {}) {
  const pending = [];
  const scope = vm.createContext({
    ...f, View: class {}, props: () => ({ part: "keys" }), layoutNode: () => null, restorePanel() {}, panelState: () => ({ pages: [] }),
    nextCommand: () => new Promise(resolve => pending.push(resolve)), ...over,
  });
  vm.runInContext([source, kit.strip(read("pins.js")), kit.strip(read("notice.js")), kit.strip(read("main.js")).replace("export default class", "globalThis.Mod = class")].join("\n"), scope);
  const mod = new scope.Mod();
  mod.init({}, { ...f.cx, focus_handle() {}, spawn: fn => fn({ ...f.cx, spawn: fn => fn(f.cx) }) });
  const send = async name => { pending.shift()(name); await flush(); };
  send.advance = () => mod.navigation.advance();
  return send;
}

async function checkCleanupDispatch() {
  const { f } = cleanupFixture(), send = keysBlock(f);
  await send("cleanup");
  assert.equal(f.overlays.length, 1, "the keys block dispatches cleanup");
  await send(closeAnswer(f.overlays[0]));
  assert.equal(f.calls[0]?.[0], "tab.close", "the keys block dispatches the confirmation too");
}

// A file handed over: it shows in Files where the layout has it, else in the person's own app.
async function checkOpenFile() {
  const f = fixture(), asked = [];
  let pages = ["files"], code = 0;
  const send = keysBlock(f, { openUrl: async path => { asked.push(path); return { code }; }, notify: n => asked.push(n.body), spaces: () => [{ id: "here", machine: null }, { id: "far", machine: "box" }], panelState: () => ({ pages }),
    setShared: (key, { space, path }) => asked.push([key, space, path]), showPage: page => asked.push(page) });
  await send("open-file:here:%2Fw%2Fa%3Ab.js");
  assert.deepEqual(asked, [["t4.openFile", "here", "/w/a:b.js"], "files"]);
  pages = []; asked.length = 0;
  await send("open-file:here:%2Fw%2Fa.js"); code = 4; await send("open-file:here:%2Fw%2Fb.js"); await send("open-file:far:%2Fw%2Fa.js");
  assert.deepEqual(asked, ["/w/a.js", "/w/b.js", "/w/b.js", "/w/a.js is on another machine."], "one that can't be opened says so");
}

async function check() {
  // One observation reads each of Herdr's lists once (a read copies the whole list), and with no agent unread it searches
  // the terminals for none of them.
  {
    const f = fixture(), reads = {};
    let scans = 0;
    const counted = Object.fromEntries(["spaces", "panes", "agents", "terminals"].map(name => [name, () => {
      reads[name] = (reads[name] ?? 0) + 1;
      const list = f[name]();
      return name === "terminals" ? Object.assign([...list], { find(...args) { scans++; return Array.prototype.find.apply(this, args); } }) : list;
    }]));
    f.state["t4-tabs.home"] = "h";
    f.spaces().push({ id: "h", machine: null, named: true, name: "Home\u200b", tabs: [{ id: "hp" }] });
    // A mod's pane has the focus, so who's in view is worked out from the panes.
    f.spaces()[0].tabs[0].active = true; f.agents()[0].focused = false;
    f.panes().push({ pane: "pm", tab: "b0", mod: "review" });
    Object.assign(f.shown, { tab: "b0", pane: "pm", agent: null });
    f.navigation(counted).advance();
    assert.deepEqual([reads, scans], [{ spaces: 1, panes: 1, agents: 1, terminals: 1 }, 0]);
  }
  // With no space open there is none to put a tab in: New picks one, as at Home.
  {
    const f = fixture(), view = f.navigation();
    f.spaces().splice(0);
    await view.handle("new", f.cx);
    assert.deepEqual(plain(f.calls), [["mod.open", { name: "t4-new-menu" }]]);
  }
  // A tab command can arrive at a new host observation before either Tabs block draws.
  {
    const f = fixture(), view = f.navigation();
    f.spaces()[0].active = false;
    f.spaces().push({ id: "h", machine: null, name: "Home\u200b", named: true, active: true, tabs: [{ id: "home-tab", active: true }] });
    await view.handle("tab:1", f.cx);
    await view.handle("tab-next", f.cx);
    assert.deepEqual(f.calls, [], "tab keys must see the same empty order as the first strip frame at Home");
  }
  // The first confirmation covers the terminals and space consequence the person saw, even if a terminal has gone away.
  // A larger scope needs a fresh answer.
  const closeRaces = [];
  {
    for (const change of ["terminal", "last tab"]) {
      const when = "dialog", f = fixture(), space = f.spaces()[0], view = f.navigation();
      space.tabs[0].active = true;
      space.tabs.push({ id: "spare" });
      const say = command => view.handle(command, f.cx);
      const closed = () => f.calls.filter(([name, args]) => name === "tab.close" && args.id === "b0");
      const changeScope = () => change === "terminal"
        ? f.panes().push({ pane: "late", tab: "b0", terminal: "late-terminal", title: "Late" })
        : space.tabs.pop();
      await say("close-tab:b0");
      const original = closeAnswer(f.overlays.pop());
      changeScope();
      try {
        await say(original);
        assert.deepEqual(closed(), [], `${when}: a new ${change} must not close on the old answer`);
        const updated = f.overlays.pop();
        assert.ok(updated, `${when}: show the new scope`);
        if (change === "terminal") assert.equal(updated.props.title, "Close 2 terminals?");
        else assert.match(updated.props.detail, /space closes too/);
        await say(original);
        assert.deepEqual(closed(), [], "the old answer cannot confirm the replacement dialog");
        const calls = f.labelled.length;
        await say(closeAnswer(updated));
        assert.equal(f.labelled.length, calls, "an unchanged scope needs no additional process checks");
        assert.deepEqual(closed(), [["tab.close", { id: "b0", confirmed: true }]]);
      } catch (e) { closeRaces.push(e); }
    }
  }
  {
    const f = fixture(), view = f.navigation();
    f.panes().push({ pane: "later-exits", tab: "b0", terminal: "other-terminal" });
    await view.handle("close-tab:b0", f.cx);
    const answer = closeAnswer(f.overlays.pop()), probes = f.labelled.length;
    f.panes().pop();
    f.spaces()[0].tabs.push({ id: "spare" });
    await view.handle(answer, f.cx);
    assert.deepEqual(f.calls, [["tab.close", { id: "b0", confirmed: true }]], "fewer terminals and no space closure need no new answer");
    assert.deepEqual([f.overlays.length, f.labelled.length], [0, probes]);
  }

  // A same-named remote Home can appear before the local space creation is reflected in spaces().
  {
    const f = fixture(), view = f.navigation(), spaces = f.spaces();
    view.arrive = id => f.calls.push(["arrive", id, f.state["t4-tabs.home"] === id]);
    const pending = view.handle("home", f.cx);
    await flush();
    const reserved = "Home\u200b";
    spaces.push({ id: "remote-home", machine: "vps", named: true, name: reserved, tabs: [{ id: "remote-shell" }, { id: "remote-page" }] });
    await f.tick();
    try {
      assert.deepEqual([f.state["t4-tabs.home"], f.calls],
        [undefined, [["space.new", { name: reserved, machine: "", folder: "/home/test", focus: false }]]], "the remote Home remains untouched and the local starter stays out of view");
      const local = { id: "local-home", machine: null, named: true, name: reserved, tabs: [{ id: "local-shell" }] };
      spaces.push(local);
      await f.tick();
      assert.equal(f.state["t4-tabs.home"], local.id);
      const adding = ["tab.new", { space: "local-home", name: "Home", mod: "t4-home", focus: false }];
      assert.deepEqual(f.calls.slice(1), [adding], "adding the page does not show Home yet");
      local.tabs.push({ id: "unrelated" }, { id: "local-page", named: true, name: "Home" });
      f.panes().push({ pane: "other", tab: "unrelated", mod: "review" });
      await f.tick();
      assert.deepEqual(f.calls.slice(1), [adding], "neither another mod tab nor a tab without the Home pane is ready to show");
      f.panes().push({ pane: "home", tab: "local-page", mod: "t4-home" });
      await f.tick(); await pending;
      assert.deepEqual(f.calls.slice(1), [adding, ["arrive", "local-home", true], ["tab.select", { id: "local-page" }], ["tab.close", { id: "local-shell", confirmed: true }]]);
    } catch (e) { closeRaces.push(e); }
  }
  if (closeRaces.length) throw new AggregateError(closeRaces, "destructive navigation races");

  // Background creation must not steal focus from a space selected while Home was getting ready.
  {
    const f = fixture(), [source, destination] = f.spaces(), view = f.navigation();
    view.arrive = id => f.calls.push(["arrive", id]);
    const pending = view.handle("home", f.cx);
    const h = { id: "h", machine: null, named: true, name: "Home\u200b", active: false, tabs: [{ id: "starter", active: true }] };
    f.spaces().push(h);
    await f.tick();
    f.calls.length = 0;
    source.active = false;
    destination.active = true;
    h.tabs.push({ id: "page", named: true, name: "Home" });
    f.panes().push({ pane: "ph", tab: "page", mod: "t4-home" });
    await f.tick(); await pending;
    assert.deepEqual(f.calls, [["tab.close", { id: "starter", confirmed: true }]], "keep the later project and remove only the starter");
    assert.equal(f.state["t4-tabs.home"], "h", "the prepared Home is available next time");
  }

  // Closing one split keeps the surviving panes in view, both through T3 and when a program ends itself.
  for (const external of [false, true]) {
    for (const kind of ["shell", "agent", "mod"]) {
      const f = fixture(), view = f.navigation(), tabs = f.spaces()[0].tabs;
      tabs[0].active = true;
      tabs.push({ id: "previous", active: false });
      f.spaces().push({ id: "h", name: "Home\u200b", named: true, machine: null, tabs: [] });
      f.panes().push({ pane: "sibling", tab: "b0", ...(kind === "mod" ? { mod: "review" } : { terminal: "sibling-terminal" }) });
      if (kind === "agent") {
        const sibling = { ...f.agents()[0], address: "sibling-terminal", pane: "sibling", focused: false, status: "done" };
        f.agents().push(sibling); f.terminals().push({ ...sibling, turn: 1, labels: { "herdr.seen": "0" } });
      }
      tabs[0].active = false; tabs[1].active = true; view.frame();
      tabs[0].active = true; tabs[1].active = false;
      Object.assign(f.shown, { tab: "b0", pane: "p0", agent: "t0" });
      view.frame(); f.calls.length = 0;
      if (!external) {
        await view.handle("close-pane-now:p0", f.cx);
        assert.deepEqual(plain(f.calls.splice(0)), [["pane.close", { pane: "p0" }]], "a split closes without selecting Home");
      }
      f.panes().splice(f.panes().findIndex(p => p.pane === "p0"), 1);
      f.agents().splice(0, 1);
      Object.assign(f.shown, { pane: "sibling", agent: kind === "agent" ? "sibling-terminal" : null });
      view.frame();
      assert.deepEqual(f.calls, [], "the next frame keeps the surviving split in view");
      assert.deepEqual(f.labelled, [], "a surviving split was intentionally left in view");
    }
  }

  // Review's tab returns to the preceding tab; its split closes alone, the tab staying.
  for (const split of [false, true]) {
    const f = fixture(), view = f.navigation(), tabs = f.spaces()[0].tabs;
    tabs[0].active = true;
    Object.assign(f.shown, { tab: "b0", pane: "p0", agent: "t0" }); view.frame();
    const reviewTab = split ? "b0" : "review";
    if (!split) { tabs[0].active = false; tabs.push({ id: reviewTab, active: true }); }
    f.panes().push({ pane: "pr", tab: reviewTab, mod: "review", terminal: null });
    Object.assign(f.shown, { tab: reviewTab, pane: "pr" }); view.frame(); f.calls.length = 0;
    await view.handle("close-pane-now:pr", f.cx);
    assert.deepEqual(plain(f.calls), split
      ? [["pane.close", { pane: "pr" }]]
      : [["tab.select", { id: "b0" }], ["pane.close", { pane: "pr" }]], "Review's tab returns before closing; its split just closes");
    assert.deepEqual(f.labelled, [], "closing Review writes no agent labels");
  }
  // A second navigation gets its own history; keys alone keep it current without asking for a strip model.
  {
    const f = fixture(), first = f.navigation(), tabs = f.spaces()[0].tabs;
    tabs.push({ id: "prog", active: false }); tabs[0].active = true; first.frame();
    tabs[0].active = false; tabs[1].active = true; first.frame();
    const second = f.navigation();
    tabs.pop(); tabs[0].active = true; f.calls.length = 0;
    second.frame(); assert.deepEqual(f.calls, [], "another view cannot inherit a close landing");
    first.frame(); assert.deepEqual(plain(f.calls), [["tab.select", { id: "b0" }]], "the first view keeps its own history");
    const h = { id: "h", machine: null, name: "Home\u200b", named: true, tabs: [] };
    f.spaces().push(h); second.advance();
    assert.equal(f.state["t4-tabs.home"], "h", "the keys-only observation claims Home");
  }
  // Home: a space of its own, in no list, and the keys that walk spaces go around it.
  {
    const f = fixture(), list = f.spaces(), view = f.navigation();
    let pending;
    const say = async command => { pending = view.handle(command, f.cx); await flush(); };
    const made = () => plain(f.calls.splice(0));
    // spaces() catches up after a command: a step waits to see the one before.
    const tick = () => f.tick();
    f.calls.length = 0;
    // Before this computer's layout is read, a Home that exists would read as missing.
    f.machines()[0].layout = "loading";
    await say("home");
    assert.deepEqual(made(), [], "too soon to tell: no second Home");
    f.machines()[0].layout = "ready";
    await say("home");
    assert.deepEqual(made(), [["space.new", { name: "Home\u200b", machine: "", folder: "/home/test", focus: false }]]);
    // A slow core: past 2s it still counts as the Home it asked for, or it'd be an orphan in the lists.
    for (let i = 0; i < 100; i++) await tick();
    assert.equal(f.state["t4-tabs.home"], undefined, "not known until it's seen");
    // In the model's middle: its place doesn't change the keys' count or the spaces' rows.
    const home = { id: "h", name: "Home\u200b", named: true, active: false, machine: null, folder: "/home/test", tabs: [{ id: "shell", name: "1", active: true }] };
    list.splice(1, 0, home);
    await tick();
    assert.equal(f.state["t4-tabs.home"], "h");
    assert.equal(view.atHome, false, "Home's layout isn't applied over the project while waiting");
    assert.deepEqual(made(), [["tab.new", { space: "h", name: "Home", mod: "t4-home", focus: false }]]);
    assert.ok(f.spaces().find(s => s.id === "h").tabs.some(c => c.id === "shell"), "the page goes in before the shell leaves");
    home.tabs.push({ id: "page", named: true, name: "Home", active: false });
    f.panes().push({ pane: "ph", tab: "page", mod: "t4-home" });
    await tick();
    assert.deepEqual(made(), [["tab.select", { id: "page" }], ["tab.close", { id: "shell", confirmed: true }]]);
    home.tabs.shift();
    list[0].active = false; home.active = home.tabs[0].active = true;
    f.panes().pop();
    await say("home");
    assert.deepEqual(made(), [["space.select", { id: "h" }]], "there's one Home");

    await pending;
    const { tabs, atHome } = view.frame();
    assert.deepEqual(plain({ tabs, atHome }), { tabs: [], atHome: true }, "Home has no visible tabs");
    await say("new");
    assert.deepEqual(made(), [["mod.open", { name: "t4-new-menu" }]], "New picks the space");
    // New's pick, a menu's New tab: the space is named, in view or not.
    for (const id of ["h", "gone"]) {
      await say(`new:${id}`);
      assert.deepEqual(made(), [["mod.open", { name: "t4-new-menu" }]], `new:${id}: Home or a space gone takes no tab, New picks`);
    }
    await say("new:s2");
    assert.deepEqual(made(), [["tab.new", { space: "s2", folder: "/work/s2" }]], "from Home, a tab in the space named, where its terminals are");
    f.shown.tab = "page";
    await say("close-tab");
    assert.deepEqual([made(), f.overlays.length], [[], 0], "a key pressed out of habit doesn't close Home");
    const panes = f.panes();
    // Home's last pane stays; a pane split in beside it (Herdr's own keys) closes as any.
    panes.push({ pane: "ph", tab: "page", mod: "t4-home", title: "Home" });
    await say("close-pane:ph");
    assert.deepEqual(made(), [], "Home's last pane stays");
    panes.push({ pane: "pb", tab: "page", terminal: "t9" });
    f.answerHc(() => ({ code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 1, name: "zsh" } }) }));
    await say("close-pane:pb");
    assert.deepEqual(made(), [["pane.close", { pane: "pb" }]]);
    panes.splice(-2);

    // Its last program ending takes the space with it, past the × above: back to a new Home, not wherever Herdr landed.
    {
      const strip = f.navigation();
      strip.frame();
      made();
      list.splice(list.indexOf(home), 1); home.active = false; list[0].active = true;
      strip.frame();
      assert.deepEqual(made(), [["t4-tabs.home", {}]]);
      strip.frame();
      assert.deepEqual(made(), [], "once");
      list[0].active = false; list.splice(1, 0, home); home.active = true;
    }

    // The spaces the keys count and walk leave Home out, wherever it sits, and wrap.
    for (const [command, id] of [["space:1", "s0"], ["space:2", "s1"], ["space:3", "s2"], ["space-next", "s0"], ["space-prev", "s2"]]) {
      await say(command);
      assert.deepEqual(made(), [["space.select", { id }]], `${command} from Home`);
    }
    await say("space:4");
    assert.deepEqual(made(), [], "past the last, nothing");

    // Going Home: the layout takes Home's shape in the same go as the select, before spaces() shows it, and not once left.
    {
      home.active = false; list[0].active = true;
      panes.push({ pane: "ph", tab: "page", mod: "t4-home", title: "Home" });
      view.arrive = id => f.calls.push(["arrive", id]);
      await say("home"); await pending;
      assert.deepEqual(made(), [["arrive", "h"], ["tab.select", { id: "page" }]], "laid out for Home, then shown");
      assert.equal(view.atHome, false, "preparing Home does not change the observed active space");
      home.active = true; list[0].active = false;
      view.advance();
      assert.equal(view.atHome, true);
      home.active = false; list[0].active = true;
      assert.equal(view.atHome, false, "left straight after: not still coming");
      home.active = true; list[0].active = false;
      panes.pop(); delete view.arrive;
    }
    home.active = false; list.find(s => s.id === "s1").active = true;
    await say("space-next");
    assert.deepEqual(made(), [["space.select", { id: "s2" }]]);
    await say("space-prev");
    assert.deepEqual(made(), [["space.select", { id: "s0" }]], "s0, not Home between");
    for (const [from, command, to] of [["s0", "space-prev", "s2"], ["s2", "space-next", "s0"]]) {
      list.forEach(s => { s.active = s.id === from; });
      await say(command);
      assert.deepEqual(made(), [["space.select", { id: to }]], `${command} wraps at ${from}`);
    }
    await say("new");
    assert.deepEqual(made(), [["tab.new", { space: "s2", folder: "/work/s2" }]], "elsewhere New is a tab there, where its terminals are");
  }

  // The keys walk the space's tabs as the bar shows them, around the ends.
  {
    const f = fixture(), tabs = f.spaces()[0].tabs;
    tabs.splice(0, tabs.length, ...["prog", "other", "mine", "kid", "rev"].map(id => ({ id, name: id, named: true, active: id === "mine" })));
    const view = f.navigation(), say = command => view.handle(command, f.cx);
    const taken = () => plain(f.calls.splice(0));
    view.frame(); taken();
    assert.deepEqual(plain(view.frame().tabs.map(c => c.id)), ["prog", "other", "mine", "kid", "rev"], "every tab of the space, in its order");
    await say("tab:3");
    assert.deepEqual(taken(), [["tab.select", { id: "mine" }]], "the third of the space");
    await say("tab:9");
    assert.deepEqual(taken(), [], "past the end, nothing");
    await say("tab-next");
    assert.deepEqual(taken(), [["tab.select", { id: "kid" }]]);
    tabs.forEach(c => { c.active = c.id === "prog"; });
    await say("tab-prev");
    assert.deepEqual(taken(), [["tab.select", { id: "rev" }]], "round the start");
  }

  {
    // A person's close asks when it ends terminals, as T3's; only the dialog's command closes.
    const f = fixture();
    f.spaces().splice(0, Infinity,
      { id: "s", active: true, tabs: [{ id: "a", name: "Alpha", named: true, active: true }, { id: "b", name: "Beta", named: true }] },
      { id: "solo", tabs: [{ id: "c", name: "Solo", named: true }] });
    f.panes().splice(0, Infinity, { pane: "p1", tab: "a", terminal: "t1" }, { pane: "p2", tab: "a", terminal: "t2" },
      { pane: "m", tab: "b", mod: "board" }, { pane: "p4", tab: "c", terminal: "t4" });
    Object.assign(f.shown, { tab: "a", pane: "p1" });
    const view = f.navigation();
    const say = command => view.handle(command, f.cx);
    // What `hc get` says: its own shell at the prompt, a program it started, a program that is the terminal, or no answer.
    const shell = { pid: 1, foreground: { pid: 1, name: "zsh" } }, program = { pid: 1, foreground: { pid: 2, name: "sleep" } }, own = { pid: 1, foreground: { pid: 1, name: "sleep" } };
    let fg = () => program;
    f.answerHc(args => ({ code: 0, stdout: JSON.stringify(fg(args[1])) }));
    f.calls.length = 0;
    await say("close-tab");
    let asked = f.overlays.pop();
    assert.deepEqual([asked.mod, asked.frame, asked.props.actions, asked.props.title, asked.props.yes], ["t4-actions", "none", "confirm", "Close 2 terminals?", "Close"], "as T3's: what ends, counted; the button says it");
    assert.match(asked.props.detail, /^This stops their running processes and clears their histories: ".+", ".+"\.$/);
    assert.doesNotMatch(asked.props.detail, /space closes/);
    await say(closeAnswer(asked));
    assert.deepEqual(f.calls.pop(), ["tab.close", { id: "a", confirmed: true }], "so the space's own ask can't follow");
    await say("close-pane");
    assert.deepEqual(f.closed.length, 1, "a second ask replaces the first");
    asked = f.overlays.pop();
    assert.deepEqual(plain(asked.props.command), { name: "t4-tabs.close-pane-now:p1" });
    await say("close-pane-now:p1");
    assert.deepEqual(f.calls.pop(), ["pane.close", { pane: "p1" }]);
    await say("close-pane:p2");
    assert.deepEqual(plain(f.overlays.pop().props.command), { name: "t4-tabs.close-pane-now:p2" }, "the pane header's × names its pane");
    assert.deepEqual(f.calls, [], "nothing closes before the answer");
    await say("close-tab");
    f.overlays.pop();
    assert.deepEqual(f.events.slice(-2), ["close", "open"], "close the previous dialog before opening the next");
    Object.assign(f.shown, { tab: "c", pane: "p4" });
    await say("close-tab");
    asked = f.overlays.pop();
    assert.equal(asked.props.title, 'Close terminal "Solo"?', "a lone pane by its tab's name, as T3's");
    assert.match(asked.props.detail, /^This stops the running process.*space closes too/, "the last tab says its space goes too");
    assert.equal(f.overlays.length, 0);
    f.spaces()[1].tabs[0].name = "x".repeat(41);
    await say("close-tab");
    assert.equal(f.overlays.pop().props.title, `Close terminal "${"x".repeat(41)}"?`, "a long name stays whole: the title wraps, as T3's");
    Object.assign(f.shown, { tab: "b", pane: "m" });
    await say("close-tab");
    assert.deepEqual(f.calls.pop(), ["tab.close", { id: "b" }], "a tab of mods has no terminal to lose");
    await say("close-pane");
    assert.deepEqual(f.calls.pop(), ["pane.close", { pane: "m" }], "nor has a mod's pane");
    await say("close-pane:p4");
    assert.deepEqual(f.calls.pop(), ["pane.close", { pane: "p4" }], "a space's last pane closes the space, which Herdr asks about itself");
    assert.equal(f.overlays.length, 0);
    // Empty panes have nothing to lose: nothing asks, and the same goes for a tab of them.
    f.calls.length = 0;
    fg = () => shell;
    await say("close-pane:p1");
    assert.deepEqual(f.calls.pop(), ["pane.close", { pane: "p1" }], "a shell at its prompt closes at once");
    await say("close-tab:a");
    assert.deepEqual(f.calls.pop(), ["tab.close", { id: "a" }], "and so does a tab of them");
    assert.equal(f.overlays.length, 0);
    fg = t => t === "t1" ? program : shell;
    await say("close-tab:a");
    assert.equal(f.overlays.pop().props.title.startsWith("Close terminal "), true, "only what's running counts");
    fg = () => own;
    await say("close-pane:p1");
    assert.ok(f.overlays.pop().props.command.name.startsWith("t4-tabs.close-pane-now:"), "a program that is the terminal is no prompt");
    fg = () => { throw new Error("no answer"); };
    await say("close-pane:p1");
    assert.ok(f.overlays.pop().props.command.name.startsWith("t4-tabs.close-pane-now:"), "no answer asks");
    Object.assign(f.shown, { tab: undefined, pane: undefined });
    f.calls.length = 0;
    await say("close-tab"); await say("close-pane");
    assert.deepEqual([f.calls, f.overlays.length], [[], 0], "with nothing focused, nothing to close");
  }

  {
    // Closing a chat stops a running agent, so it asks first, alone in its space too, where Herdr, seeing no program in it,
    // wouldn't.
    const f = fixture();
    f.spaces().splice(0, Infinity, { id: "s", active: true, tabs: [{ id: "o", name: "Other", named: true, active: true }, { id: "a", name: "Chat", named: true }] });
    f.terminals().splice(0, Infinity, { address: "t9", state: "live", labels: { "t4-chat.chat": "c-1" } });
    f.panes().splice(0, Infinity, { pane: "pc", tab: "a", mod: "t4-chat", focused: true });
    f.state["t4-chat.chats"] = { pc: { tab: "a", host: "t9", status: "idle", since: 1, title: "Chat", agent: "claude", program: null } };
    Object.assign(f.shown, { tab: "o", pane: undefined });
    const view = f.navigation();
    view.advance();
    f.spaces()[0].tabs.forEach(c => { c.active = c.id === "a"; });
    Object.assign(f.shown, { tab: "a", pane: "pc" });
    view.advance();
    f.answerHc(() => ({ code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 1, name: "t4-chat-host" } }) }));
    f.calls.length = 0;
    await view.handle("close-pane:pc", f.cx);
    assert.deepEqual(plain(f.overlays.pop().props.command), { name: "t4-tabs.close-pane-now:pc" }, "a running chat asks");
    assert.deepEqual(f.calls, []);
    // Its tab's only pane: the tab it came from shows first, so Herdr's neighbour never does.
    await view.handle("close-pane-now:pc", f.cx);
    assert.deepEqual(f.calls, [["tab.select", { id: "o" }], ["pane.close", { pane: "pc" }]]);
    f.spaces()[0].tabs.splice(0, 1);
    await view.handle("close-pane:pc", f.cx);
    assert.ok(f.overlays.pop(), "the space's last pane asks too");
  }

  {
    // A t4-chat has no host pane: its pane, once its chat said, is its host's agent. Closing it asks, and the confirmed
    // close ends the host at once.
    const f = fixture();
    f.spaces().splice(0, Infinity, { id: "s", active: true, tabs: [{ id: "o", name: "Other", active: true }, { id: "a", name: "Chat" }] });
    f.terminals().splice(0, Infinity, { address: "t9", state: "live", labels: { "t4-chat.chat": "c-1" } });
    f.panes().splice(0, Infinity, { pane: "po", tab: "o", terminal: null, mod: "t4-files" }, { pane: "pc", tab: "a", mod: "t4-chat", focused: true });
    f.state["t4-chat.chats"] = { pc: { tab: "a", host: "t9", status: "working", since: 1, title: "Fix it", agent: "claude", program: null } };
    Object.assign(f.shown, { tab: "o", pane: "po" });
    const view = f.navigation();
    view.advance();
    f.answerHc(() => ({ code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid: 1, name: "t4-chat-host" } }) }));
    await view.handle("close-pane:pc", f.cx);
    assert.deepEqual(plain(f.overlays.pop().props.command), { name: "t4-tabs.close-pane-now:pc" }, "a running chat asks");
    f.labelled.length = 0;
    await view.handle("close-pane-now:pc", f.cx);
    assert.deepEqual([f.calls.at(-1), f.labelled.at(-1)], [["pane.close", { pane: "pc" }], ["kill", "t9"]]);
    await view.handle("close-tab:a", f.cx);
    const asked = f.overlays.pop().props.command.name;
    f.labelled.length = 0;
    await view.handle(asked.slice("t4-tabs.".length), f.cx);
    assert.deepEqual([f.calls.at(-1), f.labelled.at(-1)], [["tab.close", { id: "a", confirmed: true }], ["kill", "t9"]], "and so does its tab's");
    // A sub-agent's chat: its parent runs it, so closing the chat or its tab ends nothing and asks nothing.
    f.terminals()[0].labels["t4-chat.role"] = "subagent";
    f.labelled.length = 0;
    const asks = f.overlays.length;
    await view.handle("close-pane:pc", f.cx);
    await view.handle("close-tab:a", f.cx);
    assert.deepEqual([f.overlays.length, f.calls.slice(-2), f.labelled], [asks, [["pane.close", { pane: "pc" }], ["tab.close", { id: "a" }]], []]);
  }

  // Another window on the core finds Home by its own name, and nothing that only looks like it.
  {
    const f = fixture(), list = f.spaces(), tabs = f.navigation();
    const place = (id, name, extra) => list.push({ id, name, named: true, active: false, machine: null, tabs: [], ...extra });
    place("mine", "Home");
    place("plain", "Home\u200b", { named: false });
    place("far", "Home\u200b", { machine: "kvm" });
    tabs.frame();
    assert.equal(f.state["t4-tabs.home"], undefined, "a space someone calls Home, an unnamed one, another machine's: none is this Home");
    place("h", "Home\u200b");
    tabs.frame();
    assert.equal(f.state["t4-tabs.home"], "h");
    f.state["t4-tabs.home"] = "mine"; f.calls.length = 0;
    tabs.frame(); tabs.frame();
    assert.deepEqual(plain(f.calls.filter(([name]) => name === "space.rename")), [["space.rename", { id: "mine", name: "Home\u200b" }]], "a Home made before gets the name, once");
    assert.equal(f.state["t4-tabs.home"], "mine", "the Home it knows stays");
  }

  // A focus or a zoom this mod didn't go ahead of (a toast, hc, the zoom button): the later of the two wins, once, and what the stale zoom showed gets its done back.
  {
    const f = fixture(), program = { key: "pi", name: "Pi", agent: true, tint: true, icon: "icons/pi.svg" };
    const tabs = f.spaces()[0].tabs;
    tabs.splice(0, tabs.length, ...["away", "two"].map(id => ({ id, name: id, named: true, active: false })));
    const list = [["E", "away", "idle"], ["Z", "two", "done"], ["Y", "two", "idle"]].map(([address, tab, status]) => ({ address, pane: `p${address}`, tab, space: "s0", space_name: "project 0", title: tab, status, program, state: "live", focused: false, turn: 1, labels: { "herdr.seen": "0" } }));
    f.agents().splice(0, f.agents().length, ...list);
    f.terminals().splice(0, f.terminals().length, ...list);
    f.panes().splice(0, f.panes().length, ...list.map(a => ({ ...a, terminal: a.address })));
    const view = f.navigation(), zooms = () => f.calls.filter(([name]) => ["pane.zoom", "pane.focus"].includes(name));
    const frame = (tab, on, zoomed) => {
      tabs.forEach(c => { c.active = c.id === tab; });
      f.panes().forEach(p => { p.focused = p.pane === `p${on}`; p.zoomed = p.pane === `p${zoomed}`; });
      f.agents().forEach(a => { a.focused = a.address === on; });
      f.shown.agent = on; view.frame();
    };
    frame("away", "E", "Z");
    assert.deepEqual(zooms(), [], "a zoom in a tab out of view asks nothing");
    // The stale frame shows Z, and in the focus's own step Herdr marks it seen.
    list[1].status = "idle"; list[1].labels["herdr.seen"] = "1";
    frame("two", "Y", "Z");
    assert.deepEqual(zooms(), [["pane.zoom", { pane: "pY" }]], "the focus moved: the zoom follows");
    frame("two", "Y", "Z");
    assert.equal(zooms().length, 1, "once: a repeat would toggle it off");
    assert.deepEqual(f.labelled, [], "still on screen: nothing yet");
    frame("two", "Y", "Y");
    assert.deepEqual(f.labelled.map(a => a.join(" ")), ["label Z herdr.seen=0"], "zoomed away from is out of view: its done is back");
    f.calls.length = 0;
    frame("two", "Y", "Z");
    assert.deepEqual(zooms(), [["pane.focus", { pane: "pZ" }]], "the zoom moved, the focus didn't: the focus follows");
    f.calls.length = 0;
    frame("two", "Z", "Z");
    assert.deepEqual(zooms(), [], "agreeing, nothing to do");
  }


  // A close this mod can't go ahead of (the program ending, a menu's Close): Herdr showed its pick and marked it seen, so an agent
  // that was unread a frame before gets its done back once it's out of view, Herdr's own Mark unread.
  {
    const f = fixture(), program = { key: "pi", name: "Pi", agent: true, tint: true, icon: "icons/pi.svg" };
    const tabs = f.spaces()[0].tabs;
    let view;
    const setup = () => {
      tabs.splice(0, tabs.length, ...["prog", "mine", "next"].map(id => ({ id, name: id, named: true, active: false })));
      const list = [["A", "mine", "idle"], ["N", "next", "done"]].map(([address, tab, status]) => ({ address, pane: `p-${tab}`, tab, space: "s0", space_name: "project 0", title: tab, status, program, state: "live", focused: false, turn: 1, labels: { "herdr.seen": "0" } }));
      f.agents().splice(0, f.agents().length, ...list);
      f.terminals().splice(0, f.terminals().length, ...list);
      f.panes().splice(0, f.panes().length, ...list.map(a => ({ ...a, terminal: a.address })));
      f.labelled.splice(0); f.calls.splice(0);
      view = f.navigation();
      return list;
    };
    const pick = (id, address) => { tabs.forEach(c => { c.active = c.id === id; }); f.agents().forEach(a => { a.focused = a.address === address; }); f.shown.agent = address ?? null; view.frame(); };
    // Herdr's pick: the tab goes, its right neighbour shows and, the window active, is seen.
    const exit = (id, to) => { const n = f.agents().find(a => a.tab === to); tabs.splice(tabs.findIndex(c => c.id === id), 1); f.agents().splice(f.agents().findIndex(a => a.tab === id), 1); if (n) { n.status = "idle"; n.labels["herdr.seen"] = "1"; } pick(to, n?.address); };
    const labels = () => f.labelled.map(a => a.join(" "));

    setup();
    pick("mine", "A"); exit("mine", "next");
    tabs.pop(); // The temporary neighbour also closes; only the floating keys copy is left.
    tabs.find(c => c.id === "prog").active = true;
    f.shown.agent = null;
    view.advance(); view.advance();
    assert.deepEqual(f.calls, [], "the temporary neighbour wasn't a visit: nothing remembered to go back to");
    assert.deepEqual(labels(), ["label N herdr.seen=0"], "keys alone repay the unread turn when the neighbour leaves view");

    let [, n] = setup();
    pick("mine", "A"); exit("mine", "next");
    assert.deepEqual(labels(), [], "nothing while it's still on screen");
    pick("prog");
    assert.deepEqual(labels(), ["label N herdr.seen=0"], "out of view, its done is back");
    pick("prog");
    assert.deepEqual(labels(), ["label N herdr.seen=0"], "once");

    [, n] = setup();
    pick("mine", "A"); exit("mine", "next"); n.labels["herdr.seen"] = "0"; pick("prog");
    assert.deepEqual(labels(), [], "its seen not back from the core yet: the lower write would land first, so it waits");
    n.labels["herdr.seen"] = "1"; pick("prog");
    assert.deepEqual(labels(), ["label N herdr.seen=0"]);

    [, n] = setup();
    pick("mine", "A"); exit("mine", "next");
    pick("next", "N"); f.advance(3001); pick("next", "N"); pick("prog");
    assert.deepEqual(labels(), [], "staying on it, it was seen after all");

    [, n] = setup();
    pick("mine", "A"); exit("mine", "next");
    f.advance(3000); pick("next", "N"); pick("prog");
    assert.deepEqual(labels(), ["label N herdr.seen=0"], "the debt still belongs to the unread turn at exactly three seconds");


    await new Promise(setImmediate);
    const pending = [];
    f.answerHc(() => new Promise((resolve, reject) => pending.push({ resolve, reject })));
    [, n] = setup();
    pick("mine", "A"); exit("mine", "next"); pick("prog");
    assert.equal(pending.length, 1, "the unread done starts repayment");
    pick("prog"); pick("prog");
    assert.equal(pending.length, 1, "at most one request in flight across frames");
    pending[0].resolve({ code: 1, stderr: "offline" });
    await new Promise(setImmediate);
    assert.equal(pending.length, 1, "a failed write waits for the next frame before retrying");
    assert.deepEqual(f.notifications.map(n => n.body), ["offline"], "the failure uses writeLabel's visible error path");
    pick("prog");
    assert.equal(pending.length, 2, "a later frame retries");
    pending[1].reject(new Error("still disconnected"));
    await new Promise(setImmediate);
    assert.equal(f.notifications.length, 1, "a repeated repayment failure does not repeat the error toast");
    pick("prog");
    assert.equal(pending.length, 3, "it keeps retrying after a repeated failure");
    pending[2].resolve({ code: 0 });
    await new Promise(setImmediate);
    pick("prog");
    assert.deepEqual(labels(), Array.from({ length: 3 }, () => "label N herdr.seen=0"), "each retry keeps the original unread turn");
    assert.equal(pending.length, 3, "success stops retries");
  }


  // Closing a tab with no agent goes back where the person was, not to the neighbour Herdr picks, which isn't somewhere they went.
  {
    const f = fixture(), program = { key: "pi", name: "Pi", agent: true, tint: true, icon: "icons/pi.svg" };
    const tabs = f.spaces()[0].tabs;
    tabs.splice(0, tabs.length, ...["mine", "prog", "new", "other"].map(id => ({ id, name: id, named: true, active: false })));
    const list = [["A", "mine"], ["B", "other"]].map(([address, tab]) => ({ address, pane: `p-${tab}`, tab, space: "s0", space_name: "project 0", title: tab, status: "idle", program, state: "live", focused: false }));
    f.agents().splice(0, f.agents().length, ...list);
    f.terminals().splice(0, f.terminals().length, ...list);
    f.panes().splice(0, f.panes().length, ...list.map(a => ({ ...a, terminal: a.address })));
    const view = f.navigation();
    const taken = () => JSON.parse(JSON.stringify(f.calls.splice(0)));
    const pick = (id, address) => { tabs.forEach(c => { c.active = c.id === id; }); list.forEach(a => { a.focused = a.address === address; }); f.shown.agent = address ?? null; view.frame(); };
    const gone = (id) => tabs.splice(tabs.findIndex(c => c.id === id), 1);

    pick("mine", "A"); pick("new"); taken();
    gone("new"); pick("prog");
    assert.deepEqual(taken(), [["tab.select", { id: "mine" }]], "opened from the agent, closed: back to the agent");
    pick("mine", "A"); taken();

    tabs.splice(2, 0, { id: "new", name: "new", named: true, active: false });
    pick("prog"); pick("new"); taken();
    gone("new"); pick("other", "B");
    assert.deepEqual(taken(), [["tab.select", { id: "prog" }]], "the neighbour's an agent: still back to where they were");
    pick("prog"); taken();

    // A close this mod makes goes first, so Herdr's neighbour is never shown: that would cost an agent its unread done.
    {
      const closer = f.navigation();
      const say = command => closer.handle(command, f.cx);
      const see = (id, address) => { tabs.forEach(c => { c.active = c.id === id; }); list.forEach(a => { a.focused = a.address === address; }); f.shown.agent = address ?? null; closer.frame(); };
      tabs.splice(2, 0, { id: "new", name: "new", named: true, active: false });
      f.panes().push({ pane: "p-new", terminal: null, mod: "x", tab: "new", title: "x" });
      see("mine", "A"); see("new"); taken();
      await say("close-tab:new");
      assert.deepEqual(taken(), [["tab.select", { id: "mine" }], ["tab.close", { id: "new" }]], "back first, then the close");
      await say("close-pane:p-new");
      assert.deepEqual(taken(), [["tab.select", { id: "mine" }], ["pane.close", { pane: "p-new" }]], "a tab's lone pane too");
      see("prog"); taken();
      await say("close-tab:new");
      assert.deepEqual(taken(), [["tab.close", { id: "new" }]], "out of view, closing it moves nothing");
      f.state["t4-tabs.home"] = "h"; f.spaces().push({ id: "h", name: "Home\u200b", machine: null, active: false, tabs: [{ id: "hp", name: "Home" }] });
      see("mine", "A"); taken();
      await say("close-tab:mine");
      await say(closeAnswer(f.overlays.pop()));
      assert.deepEqual(taken(), [["tab.select", { id: "new" }], ["tab.close", { id: "mine", confirmed: true }]], "the agent in view goes back to the tab last shown, as any tab: back first, then the close");
      see("mine", "A"); taken();
      const all = tabs.splice(0, tabs.length, ...tabs.filter(c => c.id === "mine"));
      await say("close-tab:mine");
      await say(closeAnswer(f.overlays.pop()));
      assert.deepEqual(taken(), [["tab.close", { id: "mine", confirmed: true }]], "its space's last tab takes the space: nowhere to go back to");
      tabs.splice(0, tabs.length, ...all);
      // Herdr moved the space's own active tab to the closed one's neighbour, out of sight: a key back mustn't show it, which would cost it its unread done.
      see("prog"); see("mine", "A"); taken();
      f.spaces()[0].active = false; f.spaces().at(-1).active = true; closer.frame();
      tabs.forEach(c => { c.active = c.id === "other"; });
      await say("space:1");
      assert.deepEqual(taken(), [["tab.select", { id: "mine" }]], "back to the tab last shown there, without its active tab showing on the way");
      await say("space-next");
      assert.deepEqual(taken(), [["tab.select", { id: "mine" }]], "walking there too");
      f.spaces()[0].active = true; f.spaces().at(-1).active = false;
      f.spaces().pop(); delete f.state["t4-tabs.home"]; f.panes().pop(); gone("new");
    }

    // Nowhere to go back to, as after a restart: Herdr's pick stands.
    const fresh = f.navigation();
    fresh.frame(); taken();
    gone("prog"); tabs.forEach(c => { c.active = c.id === "mine"; }); fresh.frame();
    assert.deepEqual(taken(), [], "no memory, no jump");
  }


  // The agent in view closed goes back where the person was, as any tab, whether this mod closed it or not.
  for (const external of [true, false]) {
    const f = fixture(), program = { key: "pi", name: "Pi", agent: true, tint: true, icon: "icons/pi.svg" };
    const tabs = f.spaces()[0].tabs;
    tabs.splice(0, tabs.length, ...["was", "mine", "next"].map(id => ({ id, name: id, named: true, active: false })));
    const list = [["W", "was"], ["A", "mine"], ["N", "next"]].map(([address, tab]) => ({ address, pane: `p-${tab}`, tab, space: "s0", space_name: "project 0", title: tab, status: "idle", program, state: "live", focused: false }));
    f.agents().splice(0, f.agents().length, ...list);
    f.terminals().splice(0, f.terminals().length, ...list);
    f.panes().splice(0, f.panes().length, ...list.map(a => ({ ...a, terminal: a.address })));
    f.state["t4-tabs.home"] = "h"; f.spaces().push({ id: "h", name: "Home\u200b", named: true, machine: null, active: false, tabs: [{ id: "hp", name: "Home" }] });
    const view = f.navigation();
    const pick = (id, address) => { tabs.forEach(c => { c.active = c.id === id; }); list.forEach(a => { a.focused = a.address === address; }); f.shown.agent = address ?? null; view.frame(); };
    pick("was", "W"); pick("mine", "A"); f.calls.length = 0;
    if (external) {
      tabs.splice(tabs.findIndex(c => c.id === "mine"), 1); f.agents().splice(f.agents().findIndex(a => a.address === "A"), 1);
      pick("next", "N");
      assert.deepEqual(plain(f.calls.splice(0)), [["tab.select", { id: "was" }]], "a program ending goes back, not Home");
    } else {
      await view.handle("close-tab:mine", f.cx);
      await view.handle(closeAnswer(f.overlays.pop()), f.cx);
      assert.deepEqual(plain(f.calls.splice(0)), [["tab.select", { id: "was" }], ["tab.close", { id: "mine", confirmed: true }]], "back first, then the close");
    }
  }

  // The layout's settings (t4.settings): a dialog of t4-chrome's, opened by the key this bar answers; one at a time.
  {
    const f = fixture(), view = f.navigation();
    await view.handle("settings", f.cx);
    assert.deepEqual(plain(f.overlays), [{ mod: "t4-chrome", kind: "dialog", width: 880, props: { view: "settings" } }]);
    await view.handle("settings", f.cx);
    assert.deepEqual([f.closed, f.overlays.length], [[1], 2], "pressed again, it replaces the open one");
  }

  // The Home preference picks the first visible tab, whether a custom mod or the Terminal.
  for (const mod of ["review", null]) {
    const f = fixture(), list = f.spaces(), view = f.navigation();
    f.state["t4.settings"] = { homeMod: mod };
    const pending = view.handle("home", f.cx); await flush();
    assert.deepEqual(plain(f.calls.splice(0)), [["space.new", { name: "Home\u200b", machine: "", folder: "/home/test", focus: false }]]);
    const h = { id: "h", name: "Home\u200b", named: true, active: false, machine: null, folder: "/home/test", tabs: [{ id: "shell", name: "1", active: true }] };
    list.push(h);
    view.arrive = id => f.calls.push(["arrive", id, f.state["t4-tabs.home"] === id]);
    await f.tick();
    if (mod) {
      assert.deepEqual(plain(f.calls.splice(0)), [["tab.new", { space: "h", name: "Home", mod: "review", focus: false }]]);
      h.tabs.push({ id: "page", named: true, name: "Home" });
      f.panes().push({ pane: "pr", tab: "page", mod: "review" });
      await f.tick();
      assert.deepEqual(plain(f.calls.splice(0)), [["arrive", "h", true], ["tab.select", { id: "page" }], ["tab.close", { id: "shell", confirmed: true }]]);
    } else {
      assert.deepEqual(plain(f.calls.splice(0)), [["arrive", "h", true], ["tab.select", { id: "shell" }]], "Terminal is selected directly and kept");
    }
    await pending;
    if (mod) {
      h.tabs.shift();
      await view.handle("close-pane:pr", f.cx);
      assert.deepEqual(f.calls, [], "Home's mod stays");
    }
  }

  // Home is one thing alone: its own tab, a lone pane that's the setting's mod or, set so, a shell. Another mod there, or an
  // idle shell when a mod is wanted, gives way to it; a busy shell keeps its tab and Home gets a new one.
  {
    const f = fixture(), ps = f.panes(), list = f.spaces(), every = f.agents();
    f.state["t4-tabs.home"] = "h";
    const home = { id: "h", name: "Home\u200b", named: true, machine: null, tabs: [] };
    list.push(home);
    let n = 0, busy = false;
    const tabOf = (pane) => ps.find(p => p.pane === pane)?.tab;
    // Herdr, as far as Home needs it: a new tab, a split, a close.
    const run = (name, args = {}) => {
      f.run(name, args);
      const extra = args.mod ? { mod: args.mod } : { terminal: `tn${++n}` };
      if (name === "tab.new") { const id = `new${++n}`; home.tabs.push({ id }); ps.push({ pane: `pn${n}`, tab: id, ...extra }); }
      if (name === "pane.split") ps.push({ pane: `px${++n}`, tab: tabOf(args.pane), ...extra });
      if (name === "pane.close") ps.splice(ps.findIndex(p => p.pane === args.pane), 1);
    };
    const hc = () => Promise.resolve({ code: 0, stdout: JSON.stringify({ pid: 1, foreground: busy ? { pid: 2, name: "lazygit" } : { pid: 1, name: "zsh" } }) });
    const view = f.navigation({ run, hc });
    // A step waits to see the one before: time moves until the command is through.
    const say = async (command, mod, panes, tabs = [...new Set(panes.map(p => p.tab))]) => {
      ps.splice(2, Infinity, ...panes.map(p => ({ ...p }))); home.tabs = tabs.map(id => ({ id })); f.calls.length = 0;
      f.state["t4.settings"] = { homeMod: mod };
      let done = false;
      const pending = view.handle(command, f.cx).then(() => { done = true; });
      for (let i = 0; i < 40 && !done; i++) { await flush(); if (!done && f.timers.length) f.timers.pop().fn(); }
      await pending;
      return plain(f.calls);
    };
    const page = { pane: "ph", tab: "ht", mod: "t4-home" }, shell = { pane: "ps", tab: "ht", terminal: "t9" };
    assert.deepEqual(await say("home", "t4-home", [page]), [["tab.select", { id: "ht" }]]);
    assert.deepEqual(await say("home-mod", "review", [page]), [["pane.split", { direction: "right", pane: "ph", mod: "review" }], ["pane.close", { pane: "ph" }]], "a change shows at once, staying where you are");
    assert.deepEqual(await say("home-mod", null, [page]), [["pane.split", { direction: "right", pane: "ph" }], ["pane.close", { pane: "ph" }]]);
    assert.deepEqual(await say("home", "review", [page]), [["pane.split", { direction: "right", pane: "ph", mod: "review" }], ["pane.close", { pane: "ph" }], ["tab.select", { id: "ht" }]], "the setting changed");
    assert.deepEqual(await say("home", "t4-home", [shell]), [["pane.split", { direction: "right", pane: "ps", mod: "t4-home" }], ["pane.close", { pane: "ps" }], ["tab.select", { id: "ht" }]], "an idle shell gives way");
    busy = true;
    assert.deepEqual(await say("home", "t4-home", [shell]), [["tab.new", { space: "h", name: "Home", folder: "/home/test", mod: "t4-home" }]], "a program running stays; a new tab shows itself");
    busy = false;
    // Home as a terminal: the page gives way to a shell, a new tab of it has the home folder, and the shell stays.
    assert.deepEqual(await say("home", null, [page]), [["pane.split", { direction: "right", pane: "ph" }], ["pane.close", { pane: "ph" }], ["tab.select", { id: "ht" }]]);
    assert.deepEqual(await say("home", null, [shell]), [["tab.select", { id: "ht" }]]);

    // An agent started in Home turns it into an ordinary space where it is, renamed for its folder: nothing moves or parks.
    // Its old name doesn't make it Home again before the rename shows; going Home makes a new one.
    {
      const strip = f.navigation({ run });
      list.forEach(s => { s.active = s.id === "h"; });
      ps.splice(2, Infinity, { pane: "pq", tab: "ht", terminal: "t6" }); home.tabs = [{ id: "ht", active: true, named: true, name: "Home" }]; every.push({ address: "t6", tab: "ht", status: "working" });
      f.calls.length = 0; strip.frame(); strip.frame();
      assert.deepEqual(plain(f.calls), [["space.rename", { id: "h", name: "" }], ["tab.rename", { id: "ht", name: "" }]], "once, and the view stays; the tab's Home name goes too");
      assert.equal(f.state["t4-tabs.home"], null);
      assert.equal(strip.frame().atHome, false, "an ordinary space now: its tabs show");
      f.calls.length = 0;
      strip.handle("home", f.cx); await flush();
      assert.deepEqual(plain(f.calls), [["space.new", { name: "Home\u200b", machine: "", folder: "/home/test", focus: false }]], "a new Home");
      every.pop();
    }
  }

}

// Opening a new tab in a local space checks its current folder first; missing folders warn instead of failing cryptically,
// while remote spaces and checking() never probe local disk.
async function checkNewTabMissingFolder() {
  {
    // Local active space (`new`) whose live cwd under home() no longer exists: warn with ~, no tab.new.
    const f = fixture(), probed = [];
    const tabs = f.spaces()[0].tabs;
    tabs.splice(0, Infinity, { id: "mine", name: "mine", named: true, active: true }, { id: "prog", name: "prog", named: true, active: false });
    f.agents()[0].tab = "mine";
    f.panes()[0].tab = "mine";
    f.panes()[0].cwd = "/home/test/vanished";
    f.panes().push({ pane: "p-prog", tab: "prog", terminal: "t-prog" });
    const view = f.navigation({ folderExists: async (p) => { probed.push(p); return false; } });
    Object.assign(f.shown, { tab: "mine", agent: "t0" });
    view.frame();
    await view.handle("new", f.cx);
    assert.deepEqual(probed, ["/home/test/vanished"]);
    assert.deepEqual(f.calls, [], "missing local folder does not run tab.new");
    assert.deepEqual(plain(f.notifications), [{
      title: "Folder not found",
      body: "~/vanished no longer exists on this computer.",
      level: "warning",
    }]);
  }
  {
    // Local named space (`new:s1`) whose creation folder outside home() is missing, plus home boundary check (`/home/test-other`).
    const f = fixture(), probed = [];
    const view = f.navigation({ folderExists: async (p) => { probed.push(p); return false; } });
    await view.handle("new:s1", f.cx);
    assert.deepEqual(probed, ["/work/p1"]);
    assert.deepEqual(f.calls, []);
    assert.deepEqual(plain(f.notifications.splice(0)), [{
      title: "Folder not found",
      body: "/work/p1 no longer exists on this computer.",
      level: "warning",
    }]);
    f.spaces()[1].folder = "/home/test-other/proj";
    await view.handle("new:s1", f.cx);
    assert.deepEqual(plain(f.notifications.splice(0)), [{
      title: "Folder not found",
      body: "/home/test-other/proj no longer exists on this computer.",
      level: "warning",
    }], "home prefix shortening requires a path separator boundary");
    f.spaces()[1].folder = "/home/test";
    await view.handle("new:s1", f.cx);
    assert.deepEqual(plain(f.notifications.splice(0)), [{
      title: "Folder not found",
      body: "~ no longer exists on this computer.",
      level: "warning",
    }], "exact home folder shortens to ~");
  }
  {
    // Remote spaces (`new` and `new:s2`) never probe local disk and always open the tab.
    const f = fixture(), probed = [];
    f.spaces()[0].active = false;
    f.spaces()[2].active = true;
    const view = f.navigation({ folderExists: async (p) => { probed.push(p); return false; } });
    await view.handle("new", f.cx);
    await view.handle("new:s2", f.cx);
    assert.deepEqual(probed, [], "remote spaces are never probed locally");
    assert.deepEqual(plain(f.calls), [
      ["tab.new", { space: "s2", folder: "/work/s2" }],
      ["tab.new", { space: "s2", folder: "/work/s2" }],
    ]);
    assert.deepEqual(f.notifications, []);
  }
  {
    // New tab's menu: `new-agent:<space>:<agent>`, each part URI-encoded, starts that installed agent where the space is now,
    // with its own command; one not installed there says so and starts nothing.
    const f = fixture();
    const view = f.navigation();
    await view.handle(`new-agent:${encodeURIComponent("s2")}:${encodeURIComponent("Claude Code")}`, f.cx);
    await view.handle(`new-agent:${encodeURIComponent("s2")}:Pi`, f.cx);
    await view.handle(`new-agent:${encodeURIComponent("s1")}:Pi`, f.cx);
    assert.deepEqual(plain(f.calls), [
      ["tab.new", { space: "s2", folder: "/work/s2", name: "Claude Code", argv: ["claude"] }],
      ["tab.new", { space: "s2", folder: "/work/s2", name: "Pi", argv: ["pi"] }],
    ], "the agent's own command, in the space's live folder");
    assert.deepEqual(f.notifications.map((n) => n.title), ["Agent not found"], "Pi isn't installed on this computer");
  }
  {
    const f = fixture();
    const host = "/app/data/herdr-t4/android-host/123/t4-android-host";
    const view = f.navigation({ androidHost: async () => host });
    await view.handle("android", f.cx);
    assert.deepEqual(plain(f.calls), [["tab.new", { space: "s0", folder: "/work/s0", name: "Android", argv: [host] }]]);
    await view.handle("android:s1", f.cx);
    assert.deepEqual(plain(f.calls.at(-1)), ["tab.new", { space: "s1", folder: "/work/p1", name: "Android", argv: [host] }], "a qualified inactive local space opens there");
    await view.handle("android:s2", f.cx);
    assert.equal(f.notifications.at(-1).title, "Android emulator unavailable");
    assert.equal(f.calls.length, 2, "a remote space opens nothing");
    await view.handle("android:gone", f.cx);
    assert.deepEqual(plain(f.calls.at(-1)), ["mod.open", { name: "t4-new-menu" }], "a missing space opens New");
    f.state["t4-tabs.home"] = "s1";
    await view.handle("android:s1", f.cx);
    assert.deepEqual(plain(f.calls.at(-1)), ["mod.open", { name: "t4-new-menu" }], "Home opens New");
  }
  {
    const f = fixture();
    f.spaces().forEach(s => { s.active = false; });
    const view = f.navigation({ androidHost: async () => "/host" });
    await view.handle("android", f.cx);
    assert.deepEqual(plain(f.calls), [["mod.open", { name: "t4-new-menu" }]], "no active space opens New");
  }
  {
    const f = fixture();
    const view = f.navigation({ androidHost: async () => null });
    await view.handle("android:s1", f.cx);
    assert.equal(f.notifications.at(-1).title, "Android emulator unavailable");
    assert.deepEqual(f.calls, [], "a missing host starts no tab");
  }
  {
    const f = fixture();
    const view = f.navigation({ folderExists: async () => false, androidHost: async () => "/host" });
    await view.handle("android:s0", f.cx);
    assert.equal(f.notifications.at(-1).title, "Folder not found");
    assert.deepEqual(f.calls, [], "a deleted folder opens no tab");
  }
  {
    const f = fixture();
    const view = f.navigation({ androidHost: async () => { f.spaces().splice(0, 1); return "/host"; } });
    await view.handle("android:s0", f.cx);
    assert.deepEqual(plain(f.calls), [["mod.open", { name: "t4-new-menu" }]], "a space closed during lookup opens New");
  }
  {
    const f = fixture();
    let asked = false;
    const view = f.navigation({ checking: () => true, androidHost: async () => { asked = true; return "/x"; } });
    await view.handle("android:s0", f.cx);
    await view.handle("android:s2", f.cx);
    assert.equal(asked, false);
    assert.deepEqual(f.calls, []);
    assert.deepEqual(f.notifications, []);
  }
  {
    // checking() skips folder probing.
    const f = fixture(), probed = [];
    const view = f.navigation({ checking: () => true, folderExists: async (p) => { probed.push(p); return false; } });
    await view.handle("new", f.cx);
    assert.deepEqual(probed, []);
    assert.deepEqual(plain(f.calls), [["tab.new", { space: "s0", folder: "/work/s0" }]]);
  }
  {
    // Real folderExists via keysBlock + exec: code 1 warns, code 0 opens, thrown exec fails open.
    const f = fixture();
    let mode = "missing";
    const send = keysBlock(f, {
      exec: async (cmd, args) => {
        assert.equal(cmd, "sh");
        assert.equal(args[3], "/work/s0");
        if (mode === "throw") throw new Error("sh unavailable");
        return { code: mode === "missing" ? 1 : 0, stdout: "", stderr: "" };
      },
    });
    await send("new");
    assert.deepEqual(f.calls, [], "exec exit 1 blocks tab.new");
    assert.deepEqual(plain(f.notifications.splice(0)), [{
      title: "Folder not found",
      body: "/work/s0 no longer exists on this computer.",
      level: "warning",
    }]);
    mode = "ok";
    await send("new");
    assert.deepEqual(plain(f.calls.splice(0)), [["tab.new", { space: "s0", folder: "/work/s0" }]]);
    mode = "throw";
    await send("new");
    assert.deepEqual(plain(f.calls.splice(0)), [["tab.new", { space: "s0", folder: "/work/s0" }]], "exec error fails open");
    assert.deepEqual(f.notifications, []);
  }
}

async function checkPruningAndLinearScans() {
  // 1. Prune dead space entries (trail, released).
  {
    const f = fixture(), view = f.navigation();
    const s1 = f.spaces()[1];
    s1.tabs = [{ id: "b1", active: false }, { id: "b1_alt", active: true }];
    f.spaces()[0].active = false;
    s1.active = true;
    view.advance(); // records b1_alt in trail.s1

    // Remove s1 so trail.s1 is pruned, then re-add s1 with b1 active and b1_alt inactive.
    s1.active = false;
    f.spaces()[0].active = true;
    const savedS1 = f.spaces().splice(1, 1)[0];
    view.advance();
    savedS1.tabs = [{ id: "b1", active: true }, { id: "b1_alt", active: false }];
    f.spaces().splice(1, 0, savedS1);
    view.advance();
    f.calls.length = 0;
    await view.handle("space:2", f.cx);
    assert.deepEqual(f.calls, [["space.select", { id: "s1" }]], "pruned trail does not select stale tab after space closes and returns");
  }

  {
    // released: closing a released Home space prunes its id so a re-created Home with the same id is recognized.
    const f = fixture(), view = f.navigation();
    const homeSpace = { id: "h", machine: null, named: true, name: "Home\u200b", active: false, tabs: [{ id: "ht", active: true }] };
    f.state["t4-tabs.home"] = "h";
    f.spaces().push(homeSpace);
    f.agents().push({ address: "th", pane: "ph", space: "h", tab: "ht", status: "idle" });
    view.advance(); // releases h
    assert.equal(f.state["t4-tabs.home"], null);
    f.agents().pop();
    f.spaces().pop();
    view.advance(); // prunes h from released
    f.spaces().push({ id: "h", machine: null, named: true, name: "Home\u200b", active: false, tabs: [] });
    view.advance();
    assert.equal(f.state["t4-tabs.home"], "h", "pruned released id allows Home recognition again");
  }

  // 2. No O(agents * terminals) or O(spaces * tabs) quadratic scans in advance().
  {
    const N = 120;
    const baseSpaces = Array.from({ length: N }, (_, i) => ({
      id: `s${i}`, name: `sp${i}`, active: i === 0, folder: `/work/${i}`, machine: null,
      tabs: [{ id: `b${i}`, name: `t${i}`, named: true, active: true }],
    }));
    const baseAgents = Array.from({ length: N }, (_, i) => ({
      address: `a${i}`, pane: `p${i}`, space: `s${i}`, tab: `b${i}`, status: "done", focused: i === 0,
    }));
    const baseTerms = Array.from({ length: N }, (_, i) => ({
      address: `a${i}`, state: "live", status: "done", turn: 1, labels: {},
    }));
    const basePanes = Array.from({ length: N }, (_, i) => ({
      pane: `p${i}`, tab: `b${i}`, terminal: `a${i}`, cwd: `/work/${i}`,
    }));
    let termReads = 0;
    const countReads = (arr, onRead) => new Proxy(arr, {
      get(target, prop, receiver) {
        if (typeof prop === "string" && /^\d+$/.test(prop)) onRead();
        return Reflect.get(target, prop, receiver);
      },
    });
    const f = fixture();
    const view = f.navigation({
      spaces: () => baseSpaces,
      agents: () => baseAgents,
      terminals: () => countReads(baseTerms, () => { termReads++; }),
      panes: () => basePanes,
      focused: () => ({ space: "s0", tab: "b0", pane: "p0", terminal: "a0", agent: "a0" }),
    });
    view.advance();
    // With O(N) Map indexing, termReads is O(N) (~1000-2000), far below O(N^2) (> 14400 * 2).
    assert.ok(termReads < N * 20, `expected linear terminal reads for N=${N}, got ${termReads}`);
  }
}

(async () => {
  const additions = { bookmarks: checkBookmarks, cleanup: checkCleanup, dispatch: checkCleanupDispatch, openFile: checkOpenFile, missingFolder: checkNewTabMissingFolder, pruningAndLinear: checkPruningAndLinearScans };
  if (process.argv[2]) { await additions[process.argv[2]](); return; }
  for (const verify of Object.values(additions)) await verify();
  await check();
  twice = true;
  await check();
  console.log("ok: navigation, project bookmarks, and cleanup; the navigation history checks also tracked twice a frame.");
})().catch(e => { console.error(e); process.exit(1); });
