// The chat's copy of what its host sends, the pane's way to its host, and its link's ACKs.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const kit = require("./check-kit.js");
const element = kit.elements();

// A host the checks play: its registry entry, its terminals, hc's answer, and the sockets the pane opens.
const host = { entry: null, terms: [], hc: { code: 0, stdout: '{"address":"t1"}', stderr: "" }, runs: [], sockets: [] };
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
const context = vm.createContext({
  appHome: () => "/app", readTextFile: async () => (host.entry ? JSON.stringify(host.entry) : null), terminals: () => host.terms,
  hc: async (args) => { host.runs.push(args); return host.hc; },
  WebSocket: { connect: async () => { const s = socket(); host.sockets.push(s); return s.api; } },
  View: class {}, div: element, h_flex: element, v_flex: element, Textarea: { new: () => element() }, button: () => element(), ui: (n) => n,
  ScrollHandle: { new: () => ({ offset: () => ({ y: 0 }), viewport_size: () => ({ height: 0 }), content_size: () => ({ height: 0 }), scroll_to_item: (i) => scrolled.push(i) }) },
  TextareaState: { new: () => ({ text: "", set_auto_grow() {}, on() {}, value() { return this.text; }, set_value(v) { this.text = v; }, focus() {} }) },
  nextCommand: () => new Promise(() => {}), props: () => props, focused: () => null, spaces: () => [], run() {}, notify() {}, theme: () => ({}), randomUUID: () => "0",
});
const scrolled = [];
const src = ["records.js", "host.js", "link.js", "main.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import [^;]*;\r?\n/gm, "").replace(/^import \{[^}]*\} from [^;]*;\r?\n/gms, "")
  .replace(/^export default class /gm, "class ").replace(/^export (async function|function|const) /gm, "$1 ")
  + "\nglobalThis.mod = { apply, emptyChat, nextStep, connect, Chat };";
vm.runInContext(src, context);
const { apply, emptyChat, nextStep, connect, Chat } = context.mod;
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

// The pane, driven: each sleep waits for the check to let it go.
let sleeping = [];
// A task that throws ends, as Herdr's does: its error is kept.
const failed = [];
let notifyThrows = false;
const cx = {
  spawn: (f) => { Promise.resolve(f(cx)).catch((e) => failed.push(e)); },
  sleep: () => new Promise((ok) => sleeping.push(ok)),
  notify() { if (notifyThrows) throw new Error("this view's context is gone"); },
  bind_keys: (b) => b.length,
};
const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(setImmediate); };
const tick = async (n = 1) => { for (let i = 0; i < n; i++) { const s = sleeping; sleeping = []; s.forEach((ok) => ok()); await settle(); } };
const hostTerm = { address: "t1", state: "live", labels: { "t4-chat.chat": "c-1" } };
let last = null;
function pane(entry = null, terms = []) {
  last?.close();
  Object.assign(host, { entry, terms, runs: [], sockets: [], hc: { code: 0, stdout: '{"address":"t1"}', stderr: "" } });
  props = { chat: "c-1", agent: "claude", cwd: "/w" };
  const p = (last = new Chat());
  p.init(props, cx);
  return p;
}

(async () => {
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

  // Linked, then the host is killed: the pane says so once, and doesn't reconnect to its port.
  p = pane({ port: 5, token: "tk", terminal: "t1" }, [hostTerm]);
  await tick(2);
  host.sockets[0].push('{"t":"welcome","v":1,"chat":"c-1","agent":"Claude Code"}\n{"t":"snapshot","items":[{"id":1,"kind":"user","text":"hi","from":null}],"queue":[],"state":{},"status":{"phase":"idle"}}');
  await settle();
  assert.deepEqual(plain([p.stand.phase, p.chat.items.length, scrolled.at(-1)]), ["linked", 1, 0]);
  host.terms = [];
  host.sockets[0].drop();
  await tick(5);
  assert.deepEqual(plain([p.stand.phase, host.sockets.length]), ["ended", 1]);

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
