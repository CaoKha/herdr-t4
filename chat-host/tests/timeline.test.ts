import { test } from "node:test";
import assert from "node:assert/strict";
import type { HostEvent } from "../events.ts";
import { applyEvent, emptyTimeline, SHOWN_LINES, type Item, type Timeline } from "../timeline.ts";

const run = (events: HostEvent[], from: Timeline = emptyTimeline()) => events.reduce((timeline, event) => applyEvent({ timeline, event }), from);
const kinds = (tl: Timeline) => tl.items.map((it) => `${it.kind}:${it.id}`);
const tool = (id: string, more: Partial<{ parent: string; title: string }> = {}): HostEvent => ({ t: "tool", id, name: "Bash", title: "ls", paths: [], input: {}, ...more });
const ask = (id: string): HostEvent => ({ t: "ask", id, ask: { kind: "permission", tool: "Bash", title: "rm -rf build", choices: [{ id: "y", label: "Allow", kind: "allow" }] } });
const status = (it: Item | undefined) => (it?.kind === "tool" ? it.status : it?.kind);
const user: HostEvent = { t: "user", id: "u1", text: "hi" };

test("text deltas build one item per id; the agent's final copy replaces what streamed", () => {
  const tl = run([user, { t: "text", id: "m1", delta: "Hel" }, { t: "text", id: "m1", delta: "lo" }, tool("t1"), { t: "text", id: "m2", delta: "Don" }, { t: "text", id: "m2", text: "Done" }]);
  assert.deepEqual(kinds(tl), ["user:u1", "text:m1", "tool:t1", "text:m2"]);
  assert.deepEqual(tl.items.map((it) => it.kind === "text" && it.text).filter(Boolean), ["Hello", "Done"]);
});

test("a tool sent again as its input streams in updates its card and keeps its result", () => {
  const tl = run([user, tool("t1", { title: "" }), { t: "tool_result", id: "t1", ok: true, output: "a", edited: [] }, tool("t1", { title: "ls -la" })]);
  assert.deepEqual(tl.items.map((it) => it.kind === "tool" && `${it.title}:${it.status}:${it.output}`), [false, "ls -la:ok:a"]);
});

test("a result before its call makes the card, which the call then names", () => {
  const tl = run([user, { t: "tool_result", id: "t9", ok: true, output: "x", edited: [] }, tool("t9"), { t: "done", why: "end" }]);
  assert.deepEqual(tl.items.map((it) => it.kind === "tool" && `${it.name}:${it.status}`), [false, "Bash:ok"]);
});

test("a repeated message or question shows once", () => {
  assert.deepEqual(kinds(run([user, user, ask("a1"), ask("a1")])), ["user:u1", "ask:a1"]);
});

test("a queued message waits in the queue, not the timeline, until the agent takes it", () => {
  let tl = run([user, { t: "queue", pending: [{ id: "u2", text: "second" }] }]);
  assert.deepEqual([tl.queue, kinds(tl)], [[{ id: "u2", text: "second" }], ["user:u1"]]);
  tl = run([{ t: "user", id: "u2", text: "second" }], tl);
  assert.deepEqual([tl.queue, kinds(tl)], [[], ["user:u1", "user:u2"]], "the echo takes it out of the queue before the adapter's next queue");
});

test("ask_closed takes away that question only, and an ask may share its tool's id", () => {
  const tl = run([user, tool("c1"), ask("c1"), ask("a2"), { t: "ask_closed", id: "c1" }]);
  assert.deepEqual(kinds(tl), ["user:u1", "tool:c1", "ask:a2"]);
});

test("a sub-agent's result doesn't end its parent; done stops both", () => {
  let tl = run([user, tool("task"), tool("sub", { parent: "task" }), { t: "text", id: "s1", parent: "task", delta: "x" }, { t: "tool_result", id: "sub", ok: true, output: "", edited: [] }]);
  assert.deepEqual(tl.items.map(status), ["user", "running", "ok", "text"]);
  tl = run([tool("sub2", { parent: "task" }), { t: "done", why: "stopped" }], tl);
  assert.deepEqual(tl.items.map(status), ["user", "stopped", "ok", "text", "stopped", "notice"]);
});

test("after done, nothing late makes it busy or running again, and a second stop adds no notice", () => {
  const tl = run([user, ask("a1"), { t: "done", why: "stopped" }, { t: "text", id: "late", delta: "x" }, tool("t2"), { t: "done", why: "stopped" }]);
  assert.equal(tl.busy, false);
  assert.deepEqual(tl.items.map(status), ["user", "notice", "text", "stopped"], "the question went with the run");
});

test("an agent's error ends the turn with its message", () => {
  const last = run([user, { t: "done", why: "error", error: "529 overloaded" }]).items.at(-1);
  assert.equal(last?.kind === "notice" && `${last.level}:${last.text}`, "error:529 overloaded");
});

test("a keyed notice replaces its last attempt and goes away when it's over", () => {
  let tl = run([user, { t: "notice", key: "retry", level: "warning", text: "Retrying (1/10)" }, { t: "notice", key: "retry", level: "warning", text: "Retrying (2/10)" }]);
  assert.deepEqual(tl.items.map((it) => it.kind === "notice" && it.text).filter(Boolean), ["Retrying (2/10)"]);
  tl = run([{ t: "notice", key: "retry", text: null }], tl);
  assert.deepEqual(kinds(tl), ["user:u1"]);
});

test("reset empties the last session's timeline and header, keeps the agent's models, and is a way out of exited", () => {
  const tl = run([
    { t: "state", state: { session: "s1", title: "Fix login", models: [{ id: "opus", name: "Opus" }], usage: { contextTokens: 10, contextWindow: 100, cost: null } } },
    user, { t: "queue", pending: [{ id: "u2", text: "y" }] }, { t: "exit", code: 1 }, { t: "reset" },
  ]);
  assert.deepEqual([tl.items, tl.queue, tl.busy, tl.exited, tl.state.session, tl.state.title, tl.state.usage, tl.state.models.length], [[], [], false, null, null, null, null, 1]);
});

test("exit ends everything and says how, until the agent works again", () => {
  let tl = run([user, tool("t1"), { t: "queue", pending: [{ id: "u2", text: "y" }] }, { t: "exit", code: 1, why: "claude: command not found" }]);
  assert.deepEqual([tl.busy, tl.queue, tl.exited, status(tl.items[1])], [false, [], { code: 1, why: "claude: command not found" }, "stopped"]);
  tl = run([{ t: "start" }], tl);
  assert.deepEqual([tl.busy, tl.exited], [true, null]);
});

test("a long output keeps its last lines; the host adds where the rest is", () => {
  const output = Array.from({ length: 50 }, (_, i) => `line ${i + 1}`).join("\r\n") + "\r\n";
  const it = run([user, tool("t1"), { t: "tool_result", id: "t1", ok: false, output, edited: [] }, { t: "output_file", id: "t1", file: "/tmp/out/t1.txt" }]).items[1];
  assert.ok(it?.kind === "tool");
  assert.deepEqual([it.status, it.lines, it.file, it.output.split("\n").length, it.output.split("\n").at(-1)], ["failed", 50, "/tmp/out/t1.txt", SHOWN_LINES, "line 50"]);
});

test("only the item an event changes gets a new object", () => {
  const before = run([user, tool("t1"), { t: "text", id: "m1", delta: "a" }, ask("a1")]);
  const events: HostEvent[] = [
    { t: "text", id: "m1", delta: "b" }, tool("t1", { title: "ls -la" }), { t: "tool_result", id: "t1", ok: true, output: "", edited: [] },
    { t: "output_file", id: "t1", file: "/f" }, { t: "ask_closed", id: "a1" }, { t: "notice", level: "info", text: "n" }, { t: "queue", pending: [] },
  ];
  for (const event of events) {
    const after = applyEvent({ timeline: before, event });
    const changed = after.items.filter((it) => !before.items.includes(it)).map((it) => it.id);
    assert.ok(changed.length <= 1, `${event.t} changed ${changed.join(", ")}`);
    assert.ok(before.items.filter((it) => !after.items.includes(it)).length <= 1, `${event.t} replaced more than one item`);
  }
  const settled = applyEvent({ timeline: before, event: { t: "done", why: "end" } });
  assert.equal(settled.items[0], before.items[0], "done keeps items it doesn't stop");
});
