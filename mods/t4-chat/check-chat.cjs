// The chat's copy of what its host sends, the pane's way to its host, and its link's ACKs.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const kit = require("./check-kit.js");
const element = kit.elements();

// A host the checks play: its registry entry, its terminals, hc's answer, and the sockets the pane opens.
const host = { watches: [], entry: null, terms: [], hc: { code: 0, stdout: '{"address":"t1"}', stderr: "" }, runs: [], sockets: [], doc: null, panes: [], focused: null, active: true };
function socket() {
  const s = { written: [], queue: [], waiting: null, closed: false };
  s.push = (m) => { if (s.waiting) { s.waiting.ok(m); s.waiting = null; } else s.queue.push(m); };
  s.drop = () => { s.closed = true; s.waiting?.no(new Error("closed")); s.waiting = null; };
  s.api = {
    write: async (m) => { if (s.closed) throw new Error("closed"); s.written.push(JSON.parse(m)); },
    read: () => s.closed ? Promise.reject(new Error("closed")) : s.queue.length ? Promise.resolve(s.queue.shift()) : new Promise((ok, no) => { s.waiting = { ok, no }; }),
    close: async () => { s.written.push("closed"); s.drop(); },
  };
  return s;
}
let props = {};
let scrollPos = { y: 0, viewport: 0, content: 0 };
const ran = [], notes = [];
const shared = {};
const context = vm.createContext({
  appHome: () => "/app", home: () => "/home/me", readTextFile: async (path) => path.endsWith("/agents.json") ? host.agents ?? null : host.entry ? JSON.stringify(host.entry) : null, terminals: () => host.terms,
  hc: async (args) => { host.runs.push(args); return host.hc; },
  WebSocket: { connect: async () => { const s = socket(); host.sockets.push(s); return s.api; } },
  View: class {}, div: element, svg: (src) => element("svg", src), h_flex: element, v_flex: element, Textarea: { new: () => element() },
  TextView: { markdown: (id, text) => element("markdown", text).id(id) }, Popup: { new: (id, trigger) => element().id(id).child(trigger) },
  ScrollHandle: { new: () => ({ offset: () => ({ y: scrollPos.y }), viewport_size: () => ({ height: scrollPos.viewport }), content_size: () => ({ height: scrollPos.content }), scroll_to_item: (i) => scrolled.push(i), release() {} }) },
  TextareaState: { new: () => ({ text: "", changed: [], set_auto_grow() {}, on(e, h) { if (e === "change") this.changed.push(h); }, value() { return this.text; },
    set_value(v) { this.text = v; this.changed.forEach((h) => h({}, { notify() {} })); }, set_selected_range(r) { this.cursor = r; }, focus() { this.focused = true; } }) },
  nextCommand: () => host.commands?.length ? Promise.resolve(host.commands.shift()) : new Promise(() => {}), props: () => props, focused: () => host.focused, spaces: () => host.spaces ?? [], run: (n, a) => { ran.push([n, a ?? null]); }, notify: (n) => { notes.push(n.title); }, randomUUID: () => "0",
  theme: () => ({}), settings: () => ({ zoom: 1 }), shared: (k) => shared[k], setShared: (k, v) => { shared[k] = v; }, keys: () => [],
  window: Object.assign(() => ({ active: host.active }), { viewport_size: () => ({ width: 1200 }) }),
  openOverlay: (spec) => { host.overlay = spec; return "overlay-1"; }, closeOverlay: (id) => { host.closedOverlay = id ?? null; },
  // What `hc connect` answers doc.get with; the watch and the sweep run only when a check starts them.
  exec: async (cmd, args) => host.exec ? host.exec(cmd, args) : ({ code: 0, stdout: `{"jsonrpc":"2.0","id":1,"result":{}}\n${JSON.stringify({ jsonrpc: "2.0", id: 2, result: { value: host.doc, version: 1 } })}\n`, stderr: "" }),
  checking: () => host.checking ?? true, panes: () => host.panes, localStorage: {}, watchFolder: () => new Promise((ok, no) => host.watches.push(Object.assign(ok, { no }))),
  knownAgents: async () => [{ key: "claude", name: "Claude Code", icon: "icons/claude.svg", tint: false, tile: null, color: null, run: ["claude"], installed: true }],
  Date, Math, Object, Array, String, Number, Boolean, JSON, Map, Set, Symbol, Promise, Error,
});
const scrolled = [];
const read = (f) => fs.readFileSync(path.join(__dirname, f), "utf8");
vm.runInContext(kit.bundle(read, "main.js") + "\nglobalThis.mod = { keepKeys, commands, continueAsChat, openChat, openSubAgent, linkTarget, turnEdits, apply, emptyChat, nextStep, connect, Chat: globalThis.Mod, answerOf, contextUsed, slashMatches, toolLabel, toolIcon, thoughtLabel, rows, composer, chatPanes, orphans, chatWord, report, readDoc, ORPHAN_AFTER };", context);
const { keepKeys, commands, continueAsChat, openChat, openSubAgent, linkTarget, turnEdits, apply, emptyChat, nextStep, connect, Chat, answerOf, contextUsed, slashMatches, toolLabel, toolIcon, thoughtLabel, rows, composer, chatPanes, orphans, chatWord, report, readDoc, ORPHAN_AFTER } = context.mod;

const plain = (v) => JSON.parse(JSON.stringify(v));

// A welcome starts over; the snapshot is the whole chat; a put adds an item or replaces it; an append grows a text only.
const chat = emptyChat();
apply(chat, { t: "put", item: { id: 9, kind: "user", text: "old" } });
apply(chat, { t: "welcome", v: 1, chat: "c-1", agent: "Pi" });
assert.deepEqual(plain(chat.items), []);
assert.equal(chat.agent, "Pi");
apply(chat, { t: "snapshot", items: [{ id: 1, kind: "user", text: "hi", from: null }], queue: [], state: { model: "m" }, status: { phase: "idle" } });
apply(chat, { t: "put", item: { id: 2, kind: "text", parent: null, thinking: false, text: "he" } });
apply(chat, { t: "append", id: 2, text: "llo" });
apply(chat, { t: "append", id: 1, text: "!" });
apply(chat, { t: "append", id: 7, text: "?" });
apply(chat, { t: "put", item: { id: 3, kind: "tool", parent: null, call: "Read", status: "running", output: "", lines: 0 } });
apply(chat, { t: "put", item: { id: 3, kind: "tool", parent: null, call: "Read", status: "ok", output: "x", lines: 1 } });
assert.deepEqual(plain(chat.items).map((x) => [x.id, x.text ?? x.status]), [[1, "hi"], [2, "hello"], [3, "ok"]]);
apply(chat, { t: "remove", id: 2 });
apply(chat, { t: "queue", queue: [{ id: 4, text: "next", from: null, queued: true }] });
apply(chat, { t: "status", status: { phase: "busy" } });
assert.deepEqual(plain([chat.items.map((x) => x.id), chat.queue.map((m) => m.id), chat.status.phase]), [[1, 3], [4], "busy"]);
apply(chat, { t: "clear" });
apply(chat, { t: "handoff", argv: ["claude", "--resume", "s"] });
assert.deepEqual(plain([chat.items, chat.handoff]), [[], ["claude", "--resume", "s"]]);

// The pane starts a host only before it ever reached one; one it started gets its time, while terminals() may not list
// it yet, then the pane gives up on it. A host runs while its terminal does: one killed outright leaves its port.
const step = (entry, stand, hostAt = () => true) => nextStep(entry, stand, { now: 100000, hostAt });
assert.equal(step({ port: 5, terminal: "t1" }, { phase: "dropped" }), "connect");
assert.equal(step({ port: 5, terminal: "t1" }, { phase: "new" }, () => false), "start", "killed: its port stayed");
assert.equal(step({ port: 5, terminal: "t1" }, { phase: "dropped" }, () => false), "ended");
assert.equal(step({ port: 5, terminal: null }, { phase: "new" }, () => false), "connect", "a host outside Herdr");
assert.equal(step({ port: null, session: "s" }, { phase: "new" }), "start", "a reopened chat starts its host again");
assert.equal(step(null, { phase: "starting", address: "t1", at: 99000 }, () => false), "wait", "not listed yet");
assert.equal(step(null, { phase: "starting", address: "t1", at: 90000 }), "wait");
assert.equal(step(null, { phase: "starting", address: "t1", at: 90000 }, () => false), "failed", "its terminal ended");
assert.equal(step(null, { phase: "starting", address: "t1", at: 0 }), "failed", "too long");
// A sub-agent's chat only reaches the host its parent started.
assert.equal(nextStep({ port: null, session: "s" }, { phase: "new" }, { now: 0, hostAt: () => true, own: false }), "ended");

// The pane, driven: each sleep waits for the check to let it go.
let sleeping = [];
let timers = [];
let notified = 0;
// A task that throws ends, as Herdr's does: its error is kept.
const failed = [];
let notifyThrows = false;
const cx = {
  spawn: (f) => { Promise.resolve(f(cx)).catch((e) => failed.push(e)); },
  sleep: () => new Promise((ok) => sleeping.push(ok)),
  timer: { after: (ms, f) => { const t = { f, cancelled: false }; timers.push(t); return { cancel: () => { t.cancelled = true; } }; }, every: () => ({ cancel() {} }) },
  notify() { notified++; if (notifyThrows) throw new Error("this view's context is gone"); },
  bind_keys: (b) => b.length,
  stop_propagation() {},
  open_url: (url) => ran.push(["open_url", url]),
  write_to_clipboard: (text) => { host.clipboard = text; },
  read_from_clipboard: () => host.clipboard ?? undefined,
  focus_handle: () => ({ focus() {}, is_focused: () => true }),
};
const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(setImmediate); };
const tick = async (n = 1) => { for (let i = 0; i < n; i++) { const s = sleeping; sleeping = []; s.forEach((ok) => ok()); await settle(); } };
const afterLayout = () => { const ts = timers; timers = []; for (const t of ts) if (!t.cancelled) t.f(cx); };
const hostTerm = { address: "t1", state: "live", labels: { "t4-chat.chat": "c-1" } };

{
  const first = { id: "anthropic/claude-sonnet-4-5", name: "Claude Sonnet 4.5" };
  const second = { id: "openrouter/anthropic/claude-sonnet-4-5", name: "Claude Sonnet 4.5" };
  const unnamed = { id: "openrouter/deepseek/deepseek-v3" };
  const chat = { ...emptyChat(), state: { model: first.id, models: [first, second, unnamed] } };
  const sent = [];
  const view = { agent: "pi", input: { value: () => "" }, slashItems: () => [], menu: { id: "t4-chat-model", at: -1 }, send: (msg) => sent.push(msg) };
  const t = { foreground: "#ffffff" };
  const draw = () => composer(view, t, chat);
  const row = (tree, i) => kit.find(tree, `t4-chat-model-item-${i}`);
  const pi = draw();
  assert.deepEqual([0, 1, 2].map((i) => kit.strings(row(pi, i))[0]), [
    "anthropic/Claude Sonnet 4.5", "openrouter/Claude Sonnet 4.5", "openrouter/deepseek/deepseek-v3",
  ]);
  kit.fire(row(pi, 1), "on_click", {}, cx);
  assert.deepEqual(plain(sent), [{ t: "set", setting: "model", value: second.id }]);
  view.agent = "codex";
  view.menu = { id: "t4-chat-model", at: -1 };
  assert.equal(kit.strings(row(draw(), 1))[0], "Claude Sonnet 4.5", "only Pi treats the model ID as provider/id");
}

let last = null;
function pane(entry = null, terms = []) {
  last?.close();
  timers = [];
  scrollPos = { y: 0, viewport: 0, content: 0 };
  Object.assign(host, { entry, terms, runs: [], sockets: [], checking: true, hc: { code: 0, stdout: '{"address":"t1"}', stderr: "" } });
  props = { chat: "c-1", agent: "claude", cwd: "/w" };
  const p = (last = new Chat());
  p.init(props, cx);
  return p;
}

(async () => {
  // Herdr drops the bindings a mod added whenever keys.json is written: a copy puts the chat's back when it starts and after
  // each write (at once, then twice later; a burst's last write only), seen by the home's path or through its link, or in
  // a batch too big to list; not after other changes, a refused watch or a reclaimed one, as each rebind adds them again.
  {
    const binds = [];
    const kcx = { ...cx, bind_keys: (b) => binds.push(b.map((k) => k.keystroke).join()) };
    kcx.spawn = (f) => { Promise.resolve(f(kcx)).catch((e) => failed.push(e)); };
    host.exec = async () => ({ code: 0, stdout: "/real/app\n", stderr: "" });
    const write = async (batch) => { host.watches.shift()(batch); await settle(); await tick(2); return binds.length; };
    kcx.spawn(keepKeys);
    await settle();
    assert.equal(binds.length, 1, "bound at once");
    assert.ok(binds[0].startsWith("enter,"), "Enter sends");
    await tick(2);
    assert.equal(binds.length, 3, "and twice later, as an update may rebuild the keymap while a copy starts");
    assert.equal(await write(["/real/app/data/herdr-t4/chats/c-1.json"]), 3, "another file");
    assert.equal(await write(["/app/keys.json"]), 6, "the home's path");
    assert.equal(await write(["/real/app/keys.json"]), 9, "its real path");
    assert.equal(await write(["/real/app"]), 12, "too many changes to list");
    assert.equal(await write(["/app"]), 15);
    host.watches.shift()(["/app/keys.json"]);
    await settle();
    host.watches.shift()(["/app/keys.json"]);
    await settle();
    await tick(2);
    assert.equal(binds.length, 19, "a burst: its first write's at once, then its last's three");
    assert.equal(await write([]), 19, "reclaimed: no rebind");
    assert.equal(host.watches.length, 1, "watched again at once");
    host.watches.shift()([]);
    await settle();
    assert.deepEqual([host.watches.length, sleeping.length], [0, 1], "reclaimed again at once: later");
    await tick();
    host.watches.shift().no(new Error("too many folders"));
    await settle();
    assert.deepEqual([host.watches.length, sleeping.length], [0, 1], "a refused watch: asked again later");
    await tick();
    assert.deepEqual([binds.length, host.watches.length], [19, 1], "and no rebind");
    host.exec = null;
    host.watches = [];
  }
  // A chat pane keeps the keys too, as the layout's commands block isn't there in another layout.
  {
    let bound = 0;
    const bind = cx.bind_keys;
    cx.bind_keys = (b) => (bound++, bind(b));
    pane();
    cx.bind_keys = bind;
    assert.equal(bound, 1);
  }

  // The host runs the agent's path update recorded.
  host.agents = '{"claude":"/opt/bin/claude"}';
  pane();
  await tick(2);
  assert.deepEqual(plain(host.runs[0].slice(host.runs[0].indexOf("--agent"), host.runs[0].indexOf("--cwd", 9))), ["--agent", "claude", "--program", "/opt/bin/claude"]);
  host.agents = null;

  // A failed start stays failed, and Start again runs one loop, not two.
  let p = pane();
  host.hc = { code: 1, stdout: "", stderr: "spawn_failed" };
  await tick(5);
  assert.deepEqual(plain([p.stand.phase, host.runs.length]), ["failed", 1]);
  p.again(cx);
  await tick(5);
  assert.deepEqual(plain([p.stand.phase, host.runs.length]), ["failed", 2]);

  // A host killed outright leaves its port: the pane starts one, and doesn't connect to the dead one.
  p = pane({ port: 5, token: "tk", terminal: "t9" });
  await tick(3);
  assert.deepEqual(plain([p.stand.phase, host.runs.length, host.sockets.length]), ["starting", 1, 0]);
  assert.ok(!host.runs[0].includes("--program"), "no recorded path: the agent's name on PATH");

  // Linked, then the host is killed: the pane says so once, and doesn't reconnect to its port.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  host.sockets[0].push('{"t":"welcome","v":1,"chat":"c-1","agent":"Claude Code"}\n{"t":"snapshot","items":[{"id":1,"kind":"user","text":"hi","from":null}],"queue":[],"state":{},"status":{"phase":"idle"}}');
  await settle();
  p.render(cx);
  assert.deepEqual(plain([p.stand.phase, p.chat.items.length, scrolled.at(-1)]), ["linked", 1, 2], "to the mark after the last row");
  // Linked, there's nothing to say: no bar, as the pane's header names the chat; once it ends, it says so.
  const th = { border: "#333", dim: "#888", ansi1: "#f00" };
  assert.equal(p.standing(th), null);
  host.terms = [];
  host.sockets[0].drop();
  await tick(5);
  assert.deepEqual(plain([p.stand.phase, host.sockets.length]), ["ended", 1]);
  assert.ok(kit.strings(p.standing(th)).includes("The chat's host ended"));
  // Clear session from an ended host starts a fresh host, without the old session.
  host.entry = { port: 5, token: "tk", terminal: "t1", session: "s-old" };
  host.runs.length = 0;
  p.clearSession(cx);
  await tick(2);
  assert.deepEqual(plain([p.stand.phase, host.runs.length, p.chat.items.length]), ["starting", 1, 0]);
  assert.ok(!host.runs[0].includes("--session"), "fresh: no --session");

  // An agent that exited: Start again closes its host, then starts a new one once that one ended.
  p = pane({ port: 5, token: "tk", terminal: "t1", session: "s-1" }, [hostTerm]);
  await tick(2);
  host.sockets[0].push('{"t":"status","status":{"phase":"exited","code":1,"why":"no claude"}}');
  await settle();
  p.again(cx);
  await settle();
  assert.deepEqual(host.sockets[0].written.at(-1), { t: "close" });
  Object.assign(host, { entry: { port: null, session: "s-1", terminal: "t1" }, terms: [] });
  host.sockets[0].drop();
  await tick(3);
  assert.deepEqual(plain([p.stand.phase, host.runs.length, host.runs[0].slice(-2)]), ["starting", 1, ["--session", "s-1"]]);

  // Clear session while linked: drops the conversation at once, ignores the old host while it closes, and starts a fresh
  // host without the old session; a new host token accepts messages again.
  p = pane({ port: 5, token: "tk", terminal: "t1", session: "s-old" }, [hostTerm]);
  await tick(2);
  host.sockets[0].push('{"t":"welcome","v":1,"chat":"c-1","agent":"Claude Code"}\n{"t":"snapshot","items":[{"id":1,"kind":"user","text":"old","from":null}],"queue":[],"state":{"title":"Old"},"status":{"phase":"idle"}}');
  await settle();
  p.open.add(1); p.questions.set(1, { at: 0, picks: [new Set()], others: [] }); p.selected("item-1-text", { text: "old" });
  p.pageEndId = 1; p.scrolledUp = true; p.input.set_value("draft");
  assert.equal(p.canClear(), true);
  p.clearSession(cx);
  assert.deepEqual(plain([p.chat.items, p.clearing, p.fresh, p.resume, p.pageEndId, p.scrolledUp, p.open.size, p.questions.size, p.sel.size, p.input.value()]),
    [[], true, true, null, null, false, 0, 0, 0, "draft"]);
  assert.deepEqual(plain(host.sockets[0].written.at(-1)), { t: "close" });
  p.submit("send", cx);
  assert.equal(host.sockets[0].written.at(-1).t, "close", "takes no message while clearing");
  host.sockets[0].push('{"t":"put","item":{"id":2,"kind":"user","text":"late","from":null}}');
  await settle();
  assert.deepEqual(plain(p.chat.items), [], "old host's records are ignored");
  assert.equal(p.canClear(), false, "the menu offers no Clear session while clearing");
  host.entry = { port: null, session: "s-old", terminal: "t1" };
  host.terms = [];
  host.runs.length = 0;
  host.sockets[0].drop();
  await tick(3);
  assert.deepEqual(plain([p.stand.phase, host.runs.length]), ["starting", 1]);
  assert.ok(!host.runs[0].includes("--session"), "the fresh host continues no session");
  host.terms = [hostTerm];
  host.entry = { port: 6, token: "tk2", terminal: "t1", session: null };
  await tick(2);
  assert.deepEqual(plain([p.clearing, p.fresh, p.hostToken, p.stand.phase, host.sockets.length]), [false, false, "tk2", "starting", 2]);
  host.sockets[1].push('{"t":"welcome","v":1,"chat":"c-1","agent":"Claude Code"}\n{"t":"snapshot","items":[],"queue":[],"state":{},"status":{"phase":"idle"}}');
  await settle();
  assert.deepEqual(plain([p.stand.phase, p.chat.items]), ["linked", []]);
  p.submit("send", cx);
  assert.deepEqual(plain(host.sockets[1].written.at(-1)), { t: "send", text: "draft", how: "send" });

  // A throw while linked (a reloaded mod's old context) closes the link all the same.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  notifyThrows = true;
  host.sockets[0].push('{"t":"clear"}');
  await settle();
  notifyThrows = false;
  assert.deepEqual(plain([host.sockets[0].written.at(-1), failed.length]), ["closed", 1]);

  // A closed pane closes its link.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  p.close();
  await settle();
  assert.equal(host.sockets[0].written.at(-1), "closed");

  // Continue as terminal: the host hands its agent over, then its terminal UI takes the chat's pane, starting once the
  // host has gone; the pin goes with it.
  p = pane({ port: 5, token: "tk", terminal: "t1", pid: 42 }, [hostTerm]);
  await tick(2);
  p.pane = "p2";
  host.panes = [{ pane: "p2", tab: "a", mod: "t4-chat" }];
  ran.length = 0;
  const going = p.toTerminal(cx);
  await settle();
  assert.deepEqual(host.sockets[0].written.at(-1), { t: "handoff" });
  // Meanwhile it says so, and takes no message.
  p.input.set_value("more?");
  p.submit("send", cx);
  assert.deepEqual(plain([host.sockets[0].written.at(-1), p.input.value(), kit.strings(p.standing({ border: "#333", dim: "#888", ansi1: "#f00" })).includes("Opening the terminal UI…")]), [{ t: "handoff" }, "more?", true]);
  p.input.set_value("");

  host.sockets[0].push('{"t":"handoff","argv":["claude","--resume","s-1"]}');
  for (let i = 0; i < 5 && !ran.length; i++) await tick(1);
  host.panes.push({ pane: "p3", tab: "a", terminal: "t3" });
  await tick(1);
  await going;
  assert.deepEqual(plain([ran[0][1].argv.slice(3), ...ran.slice(1)]), [["sh", "42", "/w", "claude", "--resume", "s-1"],
    ["pane.focus", { pane: "p3" }], ["pane.close", { pane: "p2" }]]);
  // A host that never answers: the chat stays, and says so.
  p = pane({ port: 5, token: "tk", terminal: "t1", pid: 42 }, [hostTerm]);
  await tick(2);
  p.pane = "p2";
  host.panes = [{ pane: "p2", tab: "a", mod: "t4-chat" }];
  ran.length = 0;
  notes.length = 0;
  const lost = p.toTerminal(cx);
  await settle();
  host.sockets[0].drop();
  await tick(2);
  await lost;
  assert.deepEqual(plain([notes, ran, p.leaving]), [["Continue as terminal"], [], false]);
  notes.length = 0;
  host.panes = [];

  // What a row says, and the context used.
  assert.deepEqual(plain([toolLabel(null), toolLabel("Bash"), toolLabel({ name: "Edit", title: "Edit a.rs", edits: true }), toolLabel({ name: "Read", title: null })]),
    ["Tool", "Bash", "Edit a.rs", "Read"]);
  assert.deepEqual(plain(["Bash", { name: "Write", edits: true }, { name: "Grep" }, null].map(toolIcon)), ["terminal", "file-pen", "eye", "wrench"]);
  assert.equal(thoughtLabel("\n**Planning** the fix\nthen"), "Planning the fix");
  assert.equal(thoughtLabel("*  *\n\n> next"), "next");
  assert.equal(thoughtLabel("**only marks**"), "only marks");
  assert.deepEqual(plain([{ context_tokens: 4200, context_window: 200000 }, { context_tokens: 84000, context_window: 200000 }, {}].map(contextUsed)), ["2.1%", "42%", null]);
  // The commands for a `/` being typed: names that start with it, then names that have it; none once the name is followed.
  const cmds = [{ name: "skill:review" }, { name: "Review" }, { name: "compact" }, { name: "plan" }];
  assert.deepEqual(plain(["/", "/re", "/RE", "/view", "/review ", "re", "/x", " /re"].map((x) => slashMatches(x, cmds).map((c) => c.name))),
    [["skill:review", "Review", "compact", "plan"], ["Review", "skill:review"], ["Review", "skill:review"], ["skill:review", "Review"], [], [], [], []]);
  assert.equal(slashMatches("/", Array.from({ length: 20 }, (_, i) => ({ name: `c${i}` }))).length, 8);
  // A question's answer, in the shapes the host takes: typed text in place of the pick where one goes, beside the picks
  // where several do, ignored where the question doesn't take it; nothing is no answer.
  const one = { multiple: false, other: true }, several = { multiple: true, other: true }, closed = { multiple: true, other: false };
  assert.deepEqual(plain([answerOf(one, new Set([1]), " mine "), answerOf(one, new Set([1]), " "), answerOf(several, new Set([2, 0]), "mine"),
    answerOf(closed, new Set([1]), "ignored"), answerOf(one, new Set(), " "), answerOf(closed, new Set(), "ignored")]),
    [{ options: [], other: "mine" }, { options: [1] }, { options: [0, 2], other: "mine" }, { options: [1] }, null, null]);

  // Drawn: every kind of row; a permission's choice and a tool's output open on a click; Working… while busy.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  const items = [
    { id: 1, kind: "user", text: "hi", from: "lead" },
    { id: 2, kind: "text", parent: null, thinking: true, text: "**Plan** it" },
    { id: 3, kind: "text", parent: null, thinking: false, text: "ok" },
    { id: 4, kind: "tool", parent: null, call: { name: "Bash", title: "ls", paths: [], edits: false, input: {} }, status: "failed", output: "a\nb", lines: 5 },
    { id: 5, kind: "ask", ask: "permission", tool: "Bash", call: 4, title: "rm -rf x", input: {}, choices: [{ label: "Allow", kind: "allow" }, { label: "Deny", kind: "deny" }] },
    { id: 6, kind: "notice", level: "error", text: "boom" },
    { id: 7, kind: "notice", level: "info", text: "compacted" },
    { id: 10, kind: "tool", parent: null, call: { name: "Bash", title: "minified", paths: [], edits: false, input: {} }, status: "ok", output: "tail", lines: 1, shortened: true },
  ];
  host.sockets[0].push(JSON.stringify({ t: "snapshot", items, queue: [{ id: 8, text: "later", from: null, queued: true }], state: { models: [], modes: [], usage: {} }, status: { phase: "busy" } }));
  await settle();
  const t = { foreground: "#ffffff", dim: "#888888", muted: "#aaaaaa", border: "#333333", input: "#444444", solid: "#eeeeee", solid_foreground: "#000000", ansi1: "#ff0000", blocked: "#ffaa00" };
  const tree = () => v_root(rows(p, t, p.chat), composer(p, t, p.chat));
  const v_root = (...kids) => { const r = element(); kids.flat().forEach((k) => r.child(k)); return r; };
  let drawn = tree();
  for (const id of ["item-1", "item-2-row", "item-3", "item-4-row", "item-5", "item-6", "item-7", "item-10-row", "working", "queued-8", "t4-chat-stop"]) assert.ok(kit.find(drawn, id), id);
  assert.ok(kit.strings(drawn).includes("From lead") && kit.strings(drawn).includes("Plan it"));
  assert.equal(kit.find(drawn, "item-4-output"), null, "shut");
  kit.fire(kit.find(drawn, "item-4-row"), "on_click", {}, cx);
  drawn = tree();
  assert.ok(kit.strings(kit.find(drawn, "item-4-output")).includes("… 3 earlier lines · Show all in a terminal"));
  kit.fire(kit.find(drawn, "item-10-row"), "on_click", {}, cx);
  drawn = tree();
  assert.ok(kit.strings(kit.find(drawn, "item-10-output")).includes("… earlier output · Show all in a terminal"));
  // The whole output, in a terminal under the chat while its host runs; a link in the text, in the browser or Files.
  ran.length = 0;
  p.pane = "p2";
  host.spaces = [{ id: "s:1", active: true }];
  kit.fire(kit.find(drawn, "item-4-whole"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "item-10-whole"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "item-3-text"), "on_link_click", "src/a.js#L3", cx);
  kit.fire(kit.find(drawn, "item-1-text"), "on_link_click", "https://example.com/x", cx);
  kit.fire(kit.find(drawn, "item-3-text"), "on_link_click", "javascript:alert(1)", cx);
  assert.deepEqual(plain(ran), [["pane.split", { direction: "down", pane: "p2", argv: ["less", "-R", "+G", "/app/data/herdr-t4/chats/c-1.out/4.txt"] }],
    ["pane.split", { direction: "down", pane: "p2", argv: ["less", "-R", "+G", "/app/data/herdr-t4/chats/c-1.out/10.txt"] }],
    ["t4-tabs.open-file:s%3A1:%2Fw%2Fsrc%2Fa.js", null], ["open_url", "https://example.com/x"]]);
  assert.deepEqual(notes.splice(0), ["Link not opened"]);
  p.stand = { phase: "ended" };
  drawn = tree();
  assert.ok(!kit.find(drawn, "item-4-whole") && kit.strings(kit.find(drawn, "item-4-output")).includes("… 3 earlier lines"), "its host gone, the file is too");
  assert.ok(!kit.find(drawn, "item-10-whole") && kit.strings(kit.find(drawn, "item-10-output")).includes("… earlier output"), "its host gone, the file is too");
  p.stand = { phase: "linked" };
  p.toggle("item-10", cx);
  p.pane = null;
  kit.fire(kit.find(drawn, "item-5-choice-1"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "queued-8-cancel"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "t4-chat-stop"), "on_click", {}, cx);
  await settle();
  assert.deepEqual(host.sockets[0].written.slice(-3), [{ t: "answer", id: 5, answer: { pick: 1 } }, { t: "cancel", id: 8 }, { t: "stop" }]);
  p.input.set_value("more");
  assert.ok(kit.find(tree(), "t4-chat-send") && !kit.find(tree(), "t4-chat-stop"), "typed while busy: send queues it");
  // A `/` offers the agent's commands; ↑/↓ light one, Enter (or Tab, or a click) puts it in the box, Escape closes them.
  p.chat.state = { ...p.chat.state, commands: [{ name: "review", description: "Review a diff" }, { name: "compact", description: null }] };
  p.input.set_value("/");
  drawn = tree();
  assert.ok(kit.find(drawn, "t4-chat-slash-0") && kit.find(drawn, "t4-chat-slash-1") && kit.strings(drawn).includes("Review a diff"));
  p.slashKey("down", cx);
  p.slashKey("enter", cx);
  assert.deepEqual(plain([p.input.value(), p.input.cursor]), ["/compact ", { start: 9, end: 9 }]);
  assert.equal(kit.find(tree(), "t4-chat-slash"), null, "the name is typed: the list goes");
  p.input.set_value("/re");
  kit.fire(kit.find(tree(), "t4-chat-slash-0"), "on_click", {}, cx);
  assert.equal(p.input.value(), "/review ");
  p.input.set_value("/");
  assert.equal(composer(p, t, p.chat).style.key_context, "T4ChatSlash", "the box's keys pick, outside it they stop");
  p.slashKey("escape", cx);
  assert.equal(kit.find(tree(), "t4-chat-slash"), null, "Escape closes it");
  p.input.set_value("");
  p.input.set_value("/");
  assert.ok(kit.find(tree(), "t4-chat-slash"), "until the text changes, even back to the same");
  // The pointer left the list: nothing lit, ↓ lights the first, Enter with none lit sends.
  p.slash.at = -1;
  p.slashKey("down", cx);
  assert.equal(p.slash.at, 0);
  p.slash.at = -1;
  p.slashKey("up", cx);
  assert.equal(p.slash.at, 1);
  p.slash.at = -1;
  p.slashKey("enter", cx);
  assert.equal(p.input.value(), "", "sent as typed");
  assert.equal(composer(p, t, p.chat).style.key_context, undefined);
  p.input.set_value("more");

  // Links: a web page; a file from the chat's folder, without the line it names; file:// on this computer only; other schemes no.
  assert.deepEqual(plain(["https://x.dev/a", "src/a.js:12:3", "./b.md#L4-L9", "/etc/hosts", "file:///tmp/a%20b", "file://server/x", "file:x", "mailto:a@b", "", "//server/x"].map((u) => linkTarget(u, "/w/"))),
    [{ kind: "web", url: "https://x.dev/a" }, { kind: "file", path: "/w/src/a.js" }, { kind: "file", path: "/w/b.md" }, { kind: "file", path: "/etc/hosts" },
      { kind: "file", path: "/tmp/a b" }, { kind: "refused", url: "file://server/x" }, { kind: "refused", url: "file:x" }, { kind: "refused", url: "mailto:a@b" }, { kind: "refused", url: "" }, { kind: "refused", url: "//server/x" }]);
  // Markdown writes a space as %20; `~` is the person's home.
  assert.deepEqual(plain(["docs/my%20file.md", "~/notes.md", "~"].map((u) => linkTarget(u, "/w", "/home/me"))),
    [{ kind: "file", path: "/w/docs/my file.md" }, { kind: "file", path: "/home/me/notes.md" }, { kind: "file", path: "/home/me" }]);

  // A turn's changed files, once, at its last item: a turn ends at the next message, or at the end once the agent is done;
  // a failed or reading call changed nothing.
  const edit = (id, paths, status = "ok", edits = true) => ({ id, kind: "tool", status, call: { name: "Edit", paths, edits } });
  const turns = [{ id: 1, kind: "user" }, edit(2, ["/w/a"]), edit(3, ["/w/a", "/w/b"]), edit(4, ["/w/c"], "failed"), edit(5, ["/w/d"], "ok", false),
    { id: 6, kind: "user" }, { id: 7, kind: "text" }, { id: 8, kind: "user" }, edit(9, ["/w/e"])];
  assert.deepEqual(plain([...turnEdits(turns, true)]), [[4, ["/w/a", "/w/b"]]]);
  assert.deepEqual(plain([...turnEdits(turns, false)]), [[4, ["/w/a", "/w/b"]], [8, ["/w/e"]]]);
  p.chat.items = turns.slice(5).map((it) => it.kind === "user" ? { ...it, text: "go" } : it.kind === "text" ? { ...it, parent: null, thinking: false, text: "ok" } : { ...it, parent: null, output: "", lines: 0 });
  p.chat.status = { phase: "idle" };
  drawn = tree();
  assert.ok(kit.strings(kit.find(drawn, "item-9-changes")).includes("Changed 1 file"));
  ran.length = 0;
  kit.fire(kit.find(drawn, "item-9-changes-review"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "item-9-changes-file-0"), "on_click", {}, cx);
  assert.deepEqual(plain(ran), [["t4-tabs.open-review", null], ["t4-tabs.open-file:s%3A1:%2Fw%2Fe", null]]);
  p.toggle("item-9", cx);
  drawn = tree();
  assert.ok(kit.strings(kit.find(drawn, "item-9-path-0")).includes("e"), "an open call's file, from the chat's folder");
  p.toggle("item-9", cx);

  // A question ask, two questions: Next waits for an answer; a pick replaces the other where only one goes; the answer
  // field is apart from the message being written; Previous keeps both; Enter in the field goes on; the last sends them.
  const question = { id: 9, kind: "ask", ask: "question", questions: [
    { text: "Which?", header: "Pick", options: [{ label: "A", description: null }, { label: "B", description: "bee" }], multiple: true, other: false },
    { text: "Why?", header: null, options: [{ label: "C", description: null }, { label: "D", description: null }], multiple: false, other: true },
  ] };
  host.sockets[0].push(JSON.stringify({ t: "put", item: question }));
  await settle();
  drawn = tree();
  assert.equal(kit.find(drawn, "ask-9-next").handlers.on_click, undefined, "nothing picked: Next waits");
  p.render(cx).handlers["on_action:t4chat_next"]({}, cx);
  assert.equal(p.questions.get(9).at, 0, "and so does Enter");
  assert.equal(kit.find(drawn, "ask-9-other"), null, "a question without other has no field");
  kit.fire(kit.find(drawn, "ask-9-option-1"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "ask-9-option-0"), "on_click", {}, cx);
  kit.fire(kit.find(tree(), "ask-9-next"), "on_click", {}, cx);
  drawn = tree();
  assert.ok(kit.strings(drawn).includes("2/2") && kit.strings(kit.find(drawn, "ask-9-next")).includes("Submit answers") && kit.find(drawn, "ask-9-other"));
  kit.fire(kit.find(drawn, "ask-9-option-0"), "on_click", {}, cx);
  kit.fire(kit.find(drawn, "ask-9-option-1"), "on_click", {}, cx);
  const lit = (i) => kit.walk(kit.find(tree(), `ask-9-option-${i}`)).some((n) => [].concat(n.style.bg)[0] === t.solid);
  assert.deepEqual([lit(0), lit(1)], [false, true]);
  p.other.set_value("because");
  assert.equal(lit(1), false, "typed text takes the pick's place");
  kit.fire(kit.find(drawn, "ask-9-back"), "on_click", {}, cx);
  assert.equal(p.other.value(), "");
  kit.fire(kit.find(tree(), "ask-9-next"), "on_click", {}, cx);
  assert.equal(p.other.value(), "because", "the second's text came back");
  assert.equal(p.input.value(), "more", "the message being written stays");
  const root = p.render(cx);
  root.handlers["on_action:t4chat_next"]({}, cx);
  await settle();
  assert.deepEqual(host.sockets[0].written.at(-1), { t: "answer", id: 9, answer: { answers: [{ options: [0, 1] }, { options: [], other: "because" }] } });

  // A reconnect to the same host keeps what was opened or picked; a new host numbers its items from 1 again, so it goes.
  p.questions.set(99, { at: 1, picks: [], others: [] });
  host.sockets[0].drop();
  await tick(2);
  assert.deepEqual([host.sockets.length, p.open.size, p.questions.has(99)], [2, 1, true]);
  host.entry = { ...host.entry, token: "tk2" };
  host.sockets[1].drop();
  await tick(2);
  assert.deepEqual([host.sockets.length, p.open.size, p.questions.size], [3, 0, 0]);

  // An input ask is answered from the message box, or dismissed.
  host.sockets[2].push(JSON.stringify({ t: "put", item: { id: 1, kind: "ask", ask: "input", title: "Name?", placeholder: null, prefill: null, multiline: false } }));
  await settle();
  drawn = tree();
  kit.fire(kit.find(drawn, "ask-1-dismiss"), "on_click", {}, cx);
  root.handlers["on_action:t4chat_send"]({}, cx);
  await settle();
  assert.deepEqual(host.sockets[2].written.slice(-2), [{ t: "answer", id: 1, answer: "dismiss" }, { t: "answer", id: 1, answer: { text: "more" } }]);

  // Scrolled up, new records don't pull the person down; the records after a send did (toEnd).
  host.sockets[2].push(JSON.stringify({ t: "remove", id: 1 }));
  await settle();
  p.render(cx);
  const before = scrolled.length;
  p.atEnd = () => false;
  host.sockets[2].push(JSON.stringify({ t: "put", item: { id: 2, kind: "text", parent: null, thinking: false, text: "more" } }));
  await settle();
  p.render(cx);
  assert.equal(scrolled.length, before);
  p.close();

  // Scroll to end: the pill shows once scrolled away from the end, hidden when it fits or is at the end; wheel and click check it.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  host.checking = false;
  p.chat.items = [{ id: 1, kind: "text", parent: null, thinking: false, text: "hi" }];
  scrollPos = { y: 0, viewport: 100, content: 100 };
  p.render(cx); afterLayout();
  assert.equal(p.scrolledUp, false, "nothing to scroll: no pill");
  const atEnd = p.atEnd;
  p.atEnd = () => false;
  p.render(cx); afterLayout();
  assert.equal(p.scrolledUp, false, "content no taller than the viewport: no pill even with a bad offset");
  p.atEnd = atEnd;
  scrollPos = { y: 0, viewport: 100, content: 500 };
  let endTree = p.render(cx);
  assert.equal(kit.find(endTree, "t4-chat-to-end"), null, "away is only known after layout");
  notified = 0; afterLayout();
  assert.deepEqual(plain([p.scrolledUp, notified]), [true, 1], "scrolled up: draws again");
  endTree = p.render(cx);
  assert.ok(kit.find(endTree, "t4-chat-to-end"));
  scrollPos.y = 400;
  notified = 0;
  kit.fire(kit.find(endTree, "t4-chat-items"), "on_scroll_wheel", { delta: { x: 0, y: -100 } }, cx);
  afterLayout();
  assert.deepEqual(plain([p.scrolledUp, notified]), [false, 1], "wheel to the end hides it");
  endTree = p.render(cx);
  assert.equal(kit.find(endTree, "t4-chat-to-end"), null);
  scrollPos = { y: 0, viewport: 100, content: 500 };
  p.render(cx); afterLayout();
  endTree = p.render(cx);
  const scrolls = scrolled.length, rowsNowFor1 = rows(p, { foreground: "#fff", dim: "#888", muted: "#aaa", border: "#333", input: "#444" }, p.chat).length;
  kit.fire(kit.find(endTree, "t4-chat-to-end"), "on_click", {}, cx);
  notified = 0;
  endTree = p.render(cx);
  assert.deepEqual(plain([scrolled.length, scrolled.at(-1), p.scrolledUp, kit.find(endTree, "t4-chat-to-end")]), [scrolls + 1, rowsNowFor1 + 1, false, null], "to the mark after the last row, hidden at once");
  scrollPos.y = 400;
  afterLayout();
  assert.deepEqual(plain([p.scrolledUp, notified]), [false, 0]);
  host.sockets[0].push(JSON.stringify({ t: "put", item: { id: 2, kind: "text", parent: null, thinking: false, text: "more" } }));
  await settle();
  const rowsNow = rows(p, { foreground: "#fff", dim: "#888", muted: "#aaa", border: "#333", input: "#444" }, p.chat).length;
  p.render(cx);
  assert.equal(scrolled.at(-1), rowsNow + 1, "at its end again: new records follow to the new end mark");
  p.close();

  // Long histories show one page of items at a time, at most 150, with Show earlier and Show later at the ends.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  p.chat.items = Array.from({ length: 200 }, (_, i) => ({ id: i + 1, kind: "text", parent: null, thinking: false, text: `m${i + 1}` }));
  let pageTree = p.render(cx);
  assert.ok(kit.find(pageTree, "t4-chat-earlier") && !kit.find(pageTree, "t4-chat-later"));
  assert.ok(!kit.find(pageTree, "item-1") && kit.find(pageTree, "item-200"), "the newest page");
  const beforePage = scrolled.length;
  kit.fire(kit.find(pageTree, "t4-chat-earlier"), "on_click", {}, cx);
  pageTree = p.render(cx);
  assert.deepEqual(plain([scrolled.length, scrolled.at(-1), Boolean(kit.find(pageTree, "t4-chat-earlier")), Boolean(kit.find(pageTree, "t4-chat-later"))]),
    [beforePage + 1, 0, false, true], "to the top of the earlier page");
  assert.ok(kit.find(pageTree, "item-1") && !kit.find(pageTree, "item-200"));
  kit.fire(kit.find(pageTree, "t4-chat-later"), "on_click", {}, cx);
  pageTree = p.render(cx);
  assert.ok(!kit.find(pageTree, "item-1") && kit.find(pageTree, "item-200") && !kit.find(pageTree, "t4-chat-later"));
  p.close();

  // Right-click copies the latest settled text selection; no selection leaves Copy disabled.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  host.sockets[0].push('{"t":"welcome","v":1,"chat":"c-1","agent":"Claude Code"}\n{"t":"snapshot","items":[],"queue":[],"state":{},"status":{"phase":"idle"}}');
  await settle();
  p.chat.items = [{ id: 1, kind: "text", parent: null, thinking: false, text: "hello world" }];
  const copyTree = p.render(cx);
  kit.fire(kit.find(copyTree, "item-1-text"), "on_selection_change", { text: "hello" }, cx);
  host.overlay = null;
  kit.fire(copyTree, "on_mouse_down:right", {}, cx);
  assert.deepEqual(plain([host.overlay.kind, host.overlay.mod, host.overlay.width, host.overlay.height, host.overlay.props]),
    ["popup", "t4-chat", 220, 101, { chatMenu: true, chat: "c-1", text: "hello", clear: true }]);
  p.selected("item-1-text", null);
  kit.fire(copyTree, "on_mouse_down:right", {}, cx);
  assert.equal(host.overlay.props.text, "", "a cleared selection copies nothing");
  p.subagent = true;
  kit.fire(copyTree, "on_mouse_down:right", {}, cx);
  assert.deepEqual(plain([host.overlay.height, host.overlay.props.clear]), [64, false], "a sub-agent has no Clear session");
  p.subagent = false;
  const savedProps = props;
  props = { chatMenu: true, chat: "c-1", text: "hello", clear: true, overlay: "ov-1" };
  const menu = new Chat(); menu.init(props, cx);
  const menuTree = menu.render(cx);
  host.clipboard = null; host.closedOverlay = null;
  kit.fire(kit.find(menuTree, "t4-chat-copy"), "on_click", {}, cx);
  assert.deepEqual(plain([host.clipboard, host.closedOverlay]), ["hello", "ov-1"]);
  ran.length = 0; host.closedOverlay = null;
  kit.fire(kit.find(menuTree, "t4-chat-quote"), "on_click", {}, cx);
  assert.deepEqual(plain([ran, host.closedOverlay]), [[["t4-chat.quote:c-1:hello", null]], "ov-1"]);
  ran.length = 0; host.closedOverlay = null;
  kit.fire(kit.find(menuTree, "t4-chat-clear"), "on_click", {}, cx);
  assert.deepEqual(plain([ran, host.closedOverlay]), [[["t4-chat.clear:c-1", null]], "ov-1"]);
  // With nothing selected, ↑/↓ skip Copy and Quote and Enter picks Clear session.
  props = { chatMenu: true, chat: "c-1", text: "", clear: true, overlay: "ov-3" };
  const emptyClear = new Chat(); emptyClear.init(props, cx);
  const emptyClearTree = emptyClear.render(cx);
  assert.equal(kit.find(emptyClearTree, "t4-chat-copy").handlers.on_click, undefined, "nothing selected: Copy disabled");
  assert.equal(kit.find(emptyClearTree, "t4-chat-quote").handlers.on_click, undefined, "nothing selected: Quote disabled");
  ran.length = 0; host.closedOverlay = null;
  kit.fire(emptyClearTree, "on_key_down", { key: "down" }, cx);
  assert.equal(emptyClear.menuAt, 2, "Down skips the disabled rows to Clear session");
  kit.fire(emptyClearTree, "on_key_down", { key: "enter" }, cx);
  assert.deepEqual(plain([ran, host.closedOverlay]), [[["t4-chat.clear:c-1", null]], "ov-3"]);
  props = { chatMenu: true, chat: "c-1", text: "", overlay: "ov-2" };
  const emptyMenu = new Chat(); emptyMenu.init(props, cx);
  const emptyTree = emptyMenu.render(cx);
  assert.equal(kit.find(emptyTree, "t4-chat-copy").handlers.on_click, undefined, "nothing selected: Copy disabled");
  assert.equal(kit.find(emptyTree, "t4-chat-quote").handlers.on_click, undefined, "nothing selected: Quote disabled");
  // Quote puts a Markdown blockquote after any typed text and focuses the message box; commands carry it from the menu.
  props = savedProps;
  p.input.set_value("existing");
  p.quote("hello\nworld", cx);
  const quoted = "> hello\n> world\n", wanted = "existing\n\n" + quoted;
  assert.deepEqual(plain([p.input.value(), p.input.cursor, p.input.focused]), [wanted, { start: wanted.length, end: wanted.length }, true]);
  p.close();
  host.commands = ["quote:c-1:a%0Ab"];
  props = { chat: "c-1", agent: "claude", cwd: "/w" };
  const qp = new Chat(); qp.init(props, cx);
  await settle();
  assert.equal(qp.input.value(), "> a\n> b\n");
  host.commands = undefined;
  qp.close();

  // Where chats are: a chat pane is the "t4-chat" mod pane whose props name it, at any depth of its tab.
  const node = (id, content, children) => ({ id, content, children });
  host.doc = { spaces: [{ id: "s1", tabs: [{ id: "a", root: node("r", null, [node("p1", { terminal: "t1" }), node("r2", null, [node("p2", { mod: "t4-chat", props: { chat: "c-1" } })])]) },
    { id: "b", root: node("p3", { mod: "t4-chat", props: { chat: "c-2" } }) }, { id: "c", root: node("p4", { mod: "t4-files", props: {} }) }] }] };
  assert.deepEqual(plain(chatPanes(await readDoc())), [{ chat: "c-1", pane: "p2", tab: "a" }, { chat: "c-2", pane: "p3", tab: "b" }]);

  // A host whose chat has no pane is ended once it has been so for ORPHAN_AFTER; one whose pane comes back, a document that
  // can't be read, another machine's host (its chat is in its own document), a sub-agent's (its parent's to end), one that
  // ended or another terminal ends nothing.
  const hostOf = (address, chat, state = "live") => ({ address, state, labels: { "t4-chat.chat": chat } });
  const sub = { address: "t3", state: "live", labels: { "t4-chat.chat": "c-5", "t4-chat.role": "subagent" } };
  const missing = new Map(), hosts = [hostOf("t5", "c-1"), hostOf("t6", "c-9"), hostOf("t7", "c-8"), hostOf("box/t5", "c-7"), hostOf("t4", "c-6", "exited"), sub, { address: "t9", state: "live", labels: {} }];
  assert.deepEqual(plain(orphans(host.doc, hosts, missing, 0)), []);
  assert.deepEqual(plain(orphans(null, hosts, missing, ORPHAN_AFTER)), [], "no document");
  const back = { spaces: [...host.doc.spaces, { id: "s2", tabs: [{ id: "d", root: node("p8", { mod: "t4-chat", props: { chat: "c-8" } }) }] }] };
  assert.deepEqual(plain(orphans(back, hosts, missing, ORPHAN_AFTER - 1)), [], "not yet");
  assert.deepEqual(plain(orphans(host.doc, hosts, missing, ORPHAN_AFTER)), ["t6"], "c-8's pane came back: its time starts again");
  assert.deepEqual(plain([...missing.keys()]), ["t6", "t7"]);
  assert.deepEqual(plain(orphans(host.doc, hosts, missing, 2 * ORPHAN_AFTER)), ["t6", "t7"]);
  orphans(host.doc, [hosts[0]], missing, ORPHAN_AFTER);
  assert.equal(missing.size, 0, "ended hosts are forgotten");

  // New chat: in the space and folder the + menu names, else the focused terminal's; never another machine's space.
  host.spaces = [{ id: "s1", folder: "/w" }, { id: "s2", machine: "box", folder: "/r" }];
  host.focused = { space: "s1", cwd: "/w/f" };
  ran.length = 0;
  openChat("codex", { space: "s1", cwd: null });
  openChat("pi");
  assert.deepEqual(plain(ran.map(([n, a]) => [n, a.space, a.props.agent, a.props.cwd])), [["tab.new", "s1", "codex", "/w"], ["tab.new", "s1", "pi", "/w/f"]]);
  assert.throws(() => openChat("pi", { space: "s2", cwd: "/r" }), /on box/);
  assert.throws(() => openChat("gemini"), /no chat for gemini/);
  assert.throws(() => openChat("pi", { space: "gone", cwd: "/w" }), /closed/);
  // The + menu's command, its space and folder URI-encoded.
  ran.length = 0;
  host.commands = ["new:codex:s1:%2Fw%2Fa%3Ab"];
  commands();
  await settle();
  assert.deepEqual(plain(ran.map(([n, a]) => [n, a.space, a.props.agent, a.props.cwd])), [["tab.new", "s1", "codex", "/w/a:b"]]);
  host.spaces = null;

  // Continue as chat: the chat opens beside the terminal UI, on the conversation the host found, its host waiting for the
  // TUI's pid; once that host runs the TUI gets SIGTERM, and its pane closes once its terminal is back at its prompt.
  const execs = [];
  let tuiAlive = 2, found = { pid: 11, session: "s-9", in_command: false };
  host.exec = async (cmd, args) => {
    execs.push([cmd, ...args].join(" "));
    if (args[0] === "tui-session") return { code: 0, stdout: JSON.stringify(found), stderr: "" };
    if (args[0] === "-0") return { code: tuiAlive-- > 0 ? 0 : 1, stdout: "", stderr: "" };
    return { code: 0, stdout: "", stderr: "" };
  };
  const shellAt = (fg) => ({ code: 0, stdout: JSON.stringify({ pid: 10, state: "live", foreground: { pid: fg, argv: ["make"], cwd: "/w/p" } }), stderr: "" });
  const chatHost = { address: "t9", state: "live", labels: { "t4-chat.chat": "c-0" } };
  /** Continue as chat on t7, whose chat pane shows, and whose host runs (`shows` "all"). */
  const take = async (agent, shows = "all") => {
    host.panes = [{ pane: "p1", tab: "a", terminal: "t7" }];
    host.terms = [];
    ran.length = 0;
    notes.length = 0;
    execs.length = 0;
    let done = false;
    const going = continueAsChat(agent, "t7", cx).then(() => null, (e) => e.message).finally(() => { done = true; });
    await settle();
    if (shows) {
      host.panes.push({ pane: "p2", tab: "a", mod: "t4-chat" });
      if (shows === "all") host.terms = [chatHost];
    }
    for (let i = 0; i < 200 && !done; i++) await tick(1);
    return going;
  };
  host.hc = shellAt(10);
  assert.equal(await take("claude"), null);
  assert.deepEqual(plain([ran, execs.filter((e) => !e.startsWith("kill -0")), notes]), [[
    ["pane.split", { direction: "right", pane: "p1", mod: "t4-chat", props: { chat: "c-0", agent: "claude", cwd: "/w/p", session: "s-9", afterPid: 11 } }],
    ["pane.focus", { pane: "p2" }], ["pane.close", { pane: "p1" }]],
    [`/app/data/herdr-t4/chat-host/current/t4-chat-host tui-session --agent claude --terminal ${shellAt(10).stdout} --cwd /w/p`, "kill -TERM 11"], []]);
  // Its shell went on to run something, or the command that started it goes on: the pane stays, said so.
  host.hc = shellAt(12);
  tuiAlive = 0;
  await take("claude");
  assert.deepEqual(plain([ran.map(([n]) => n), notes]), [["pane.split", "pane.focus"], ["Continue as chat"]]);
  host.hc = shellAt(10);
  found = { ...found, in_command: true };
  await take("claude");
  assert.deepEqual(plain([ran.map(([n]) => n), notes]), [["pane.split", "pane.focus"], ["Continue as chat"]]);
  found = { ...found, in_command: false };
  // A TUI that doesn't quit: said, the chat waits for it.
  tuiAlive = 1000;
  await take("claude");
  assert.deepEqual(plain([ran.map(([n]) => n), notes]), [["pane.split", "pane.focus"], ["Continue as chat"]]);
  tuiAlive = 0;
  // No chat pane or host showed: the terminal UI isn't stopped.
  for (const shows of [null, "pane"]) {
    assert.deepEqual(plain([await take("claude", shows), execs.some((e) => e.startsWith("kill"))]), ["The chat didn't start beside the terminal UI, which keeps running.", false], String(shows));
  }
  // The host can't tell, or is too old for it: said, nothing opened or stopped.
  host.exec = async () => ({ code: 1, stdout: "", stderr: "2 pi processes in the terminal" });
  assert.match(await take("pi"), /2 pi processes/);
  host.exec = async () => ({ code: 2, stdout: "", stderr: "usage: t4-chat-host serve" });
  assert.match(await take("pi"), /older than Continue as chat/);
  assert.deepEqual(ran, []);
  // Another machine's terminal: its pid isn't this computer's.
  host.panes = [{ pane: "p1", tab: "a", terminal: "box/t7" }];
  await assert.rejects(continueAsChat("pi", "box/t7", cx), /on this computer/);
  host.exec = null;
  host.panes = [];

  // Its chat pane's first host continues that conversation once the TUI's pid has ended; a later one, the registry's.
  last?.close();
  Object.assign(host, { entry: null, terms: [], runs: [], sockets: [], hc: { code: 0, stdout: '{"address":"t1"}', stderr: "" } });
  props = { chat: "c-0", agent: "claude", cwd: "/w/p", session: "s-9", afterPid: 11 };
  last = new Chat();
  last.init(props, cx);
  await tick(2);
  assert.deepEqual(plain(host.runs[0].slice(-4)), ["--session", "s-9", "--after-pid", "11"]);
  last.close();
  Object.assign(host, { entry: { port: null, session: "s-10", terminal: null }, runs: [] });
  last = new Chat();
  last.init(props, cx);
  await tick(2);
  assert.deepEqual(plain(host.runs[0].slice(-2)), ["--session", "s-10"], "the registry's, with no pid to wait for");

  // Open as chat: a sub-agent's chat in a new tab, by its terminal's labels, reaching its host.
  host.terms = [{ ...sub, cwd: "/w/sub", labels: { ...sub.labels, "t4-chat.agent": "claude" } }, { address: "t9", state: "live", labels: {} }];
  ran.length = 0;
  openSubAgent("t3");
  assert.deepEqual(plain(ran), [["tab.new", { mod: "t4-chat", props: { chat: "c-5", agent: "claude", cwd: "/w/sub", subagent: true } }]]);
  assert.throws(() => openSubAgent("t9"), /isn't a sub-agent's chat/);
  host.terms[0].address = "box/t3";
  assert.throws(() => openSubAgent("box/t3"), /on this computer/, "another machine's");
  host.terms = [];

  // The agent's word: an ask or a bad exit needs the person, busy works; no host, no word.
  const words = [[{ phase: "failed" }, {}], [{ phase: "starting" }, {}], [{ phase: "linked" }, { phase: "exited", code: 1 }], [{ phase: "linked" }, { phase: "exited", code: 0 }],
    [{ phase: "linked" }, { phase: "busy" }, [{ kind: "ask" }]], [{ phase: "linked" }, { phase: "busy" }], [{ phase: "linked" }, { phase: "idle" }], [{ phase: "linked" }, { phase: "waiting" }]];
  assert.deepEqual(plain(words.map(([stand, status, items = []]) => chatWord({ status, items }, stand))), [null, null, "blocked", null, "blocked", "working", "idle", null]);

  // Each chat by its pane; a chat gone takes its record, and so does one whose pane is gone while its view didn't close.
  for (const k of Object.keys(shared)) delete shared[k];
  const live = [{ pane: "p2" }, { pane: "p3" }];
  report("p2", { tab: "a", status: "blocked" }, live);
  report("p9", { tab: "a", status: "working" }, [...live, { pane: "p9" }]);
  report("p3", { tab: "b", status: null }, live);
  assert.deepEqual(plain(shared["t4-chat.chats"]), { p2: { tab: "a", status: "blocked" }, p3: { tab: "b", status: null } });
  report("p2", null, live);
  assert.deepEqual(Object.keys(shared["t4-chat.chats"]), ["p3"]);
  for (const k of Object.keys(shared)) delete shared[k];

  // A chat pane finds itself in the document, then says what its agent does: a run that ends unseen is done until the
  // person looks at its tab in the active window, a link dropped meanwhile included; its host and Claude's program go
  // with it; closing takes it back.
  props = { chat: "c-1", agent: "claude", cwd: "/w" };
  p = new Chat();
  p.init(props, cx);
  host.panes = [{ pane: "p2", tab: "a", mod: "t4-chat" }];
  const watching = p.watch(cx);
  await settle();
  assert.equal(p.pane, "p2");
  p.stand = { phase: "linked" };
  p.hostAddress = "t5";
  p.chat.status = { phase: "busy" };
  host.focused = { tab: "b" };
  await tick();
  assert.deepEqual(plain(shared["t4-chat.chats"].p2), { tab: "a", host: "t5", status: "working", since: shared["t4-chat.chats"].p2.since, title: "Claude Code", agent: "claude",
    program: { key: "claude", name: "Claude Code", icon: "icons/claude.svg", tint: false, tile: null, color: null, shell: false, agent: true }, cwd: "/w" });
  p.stand = { phase: "dropped" };
  p.chat.status = { phase: "idle" };
  await tick();
  assert.deepEqual(plain([shared["t4-chat.chats"].p2.status, shared["t4-chat.chats"].p2.host]), ["working", "t5"], "a dropped link keeps the agent");
  p.stand = { phase: "linked" };
  await tick();
  assert.equal(shared["t4-chat.chats"].p2.status, "done", "ended while another tab showed");
  host.active = false;
  host.focused = { tab: "a" };
  await tick();
  assert.equal(shared["t4-chat.chats"].p2.status, "done", "its tab, but the window is in the back");
  host.active = true;
  await tick();
  assert.equal(shared["t4-chat.chats"].p2.status, "idle", "looked at");
  host.focused = { tab: "b" };
  await tick();
  assert.equal(shared["t4-chat.chats"].p2.status, "idle", "stays read");
  p.close();
  await tick();
  await watching;
  assert.deepEqual(plain(shared["t4-chat.chats"]), {});
  host.panes = [];

  // The link says hello with the token, ACKs each message as it reads it, and splits a message into its records.
  host.sockets = [];
  const link = await connect({ port: 1, token: "tk" });
  const s = host.sockets[0];
  s.push('{"t":"clear"}\n{"t":"status","status":{"phase":"idle"}}');
  assert.deepEqual(plain(await link.next()), [{ t: "clear" }, { t: "status", status: { phase: "idle" } }]);
  assert.deepEqual(s.written, [{ t: "hello", token: "tk" }, { t: "ack" }]);
  s.drop();
  assert.equal(await link.next(), null);
  assert.equal(await link.next(), null);
  console.log("t4-chat checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
