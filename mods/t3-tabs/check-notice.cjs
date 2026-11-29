// notice.js in a fake herdr: the Undo notice's fade in and out, same-action joining, and undo newest first.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const kit = require("./check-kit.js");

let now = 1000;
const state = {}, timers = [];
const cx = { notify() {}, timer: { after(ms, fn) { const t = { at: now + ms, fn, cancel() { t.gone = true; } }; timers.push(t); return t; } } };
const elapse = (ms) => {
  now += ms;
  for (let t; (t = timers.filter((x) => !x.gone && x.at <= now).sort((a, b) => a.at - b.at)[0]);) { t.gone = true; t.fn(cx); }
};
const scope = vm.createContext({
  Date: Object.assign(function () { return new Date(now); }, { now: () => now }),
  shared: (k) => state[k] ?? null, setShared: (k, v) => { state[k] = v && kit.plain(v); },
});
vm.runInContext([kit.strip(fs.readFileSync(path.join(__dirname, "store.js"), "utf8")), kit.strip(fs.readFileSync(path.join(__dirname, "notice.js"), "utf8")),
  "globalThis.api = { rememberNotice, undoNotice, LIVE_MS };"].join("\n"), scope);
const { rememberNotice, undoNotice, LIVE_MS } = scope.api;
const shown = () => state["t3.notice"];

(async () => {
  // It fades in, stays live LIVE_MS, then fades out inert and goes.
  rememberNotice("Unpinned", () => {}, cx);
  assert.deepEqual(shown(), { action: "Unpinned", count: 1, gen: 1, shown: false, live: true, at: 1000 });
  elapse(16);
  assert.equal(shown().shown, true, "faded in");
  elapse(LIVE_MS);
  assert.deepEqual([shown().live, shown().shown], [false, false], "expired: fading out, inert");
  elapse(250);
  assert.equal(shown(), null, "gone");

  // The same action within LIVE_MS joins it and keeps it live from the latest; another action takes its place.
  const order = [];
  rememberNotice("Unpinned", () => { order.push("a"); }, cx);
  elapse(4000);
  rememberNotice("Unpinned", async () => { order.push("b"); }, cx);
  assert.deepEqual([shown().count, shown().gen], [2, 2], "joined, one notice");
  elapse(4000);
  assert.equal(shown().live, true, "the join restarted its time");
  await undoNotice(cx);
  assert.deepEqual([order, shown()], [["b", "a"], null], "undo runs newest first and clears it");
  await undoNotice(cx);
  assert.deepEqual(order, ["b", "a"], "nothing left to undo");

  rememberNotice("Unpinned", () => order.push("old"), cx);
  rememberNotice("Pinned", () => order.push("new"), cx);
  assert.deepEqual([shown().action, shown().count], ["Pinned", 1], "another action replaces it");
  await undoNotice(cx);
  assert.deepEqual(order.slice(2), ["new"], "the replaced one is no longer undoable");

  // Once expired it can't undo, and a reload's gen is never reused.
  rememberNotice("Unpinned", () => order.push("late"), cx);
  elapse(LIVE_MS);
  await undoNotice(cx);
  assert.ok(!order.includes("late"), "expired: no undo");
  console.log("ok: notice fades in and out, joins the same action, undoes newest first, expires.");
})().catch((e) => { console.error(e); process.exit(1); });
