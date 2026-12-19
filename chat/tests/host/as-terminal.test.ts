// Continue as terminal (herdr-app/mods/chat/as-terminal.js), Herdr faked: the panes it opens and closes, that a failure
// once the agent stopped resumes it, and, for real in sh, that the terminal UI waits for the host to exit.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { AFTER_HOST, toTerminal } from "../../herdr-app/mods/chat/as-terminal.js";

type Pane = { pane: string; tab: string; terminal: string | null };

function fixture(argv: string[] | null, appears = true) {
  const f = { runs: [] as unknown[][], resumed: 0, panes: [{ pane: "pc", tab: "b", terminal: null }, { pane: "ph", tab: "b", terminal: "t9" }] as Pane[] };
  const io = {
    handoff: async () => ({ argv }),
    resume: () => { f.resumed++; },
    run: (name: string, args?: object) => {
      f.runs.push([name, args]);
      if (name === "pane.split" && appears) f.panes.push({ pane: "pn", tab: "b", terminal: "tn" });
    },
    panes: () => f.panes,
    sleep: async () => {},
  };
  return { f, io, at: { pane: f.panes[0], pid: 4242, host: "t9", cwd: "/w" } };
}

test("as terminal: the TUI takes the chat's pane, after the host, with the settings' program and the agent's pin", async () => {
  const { f, io, at } = fixture(["env", "HERDR_CHAT_HANDOFF=/h", "pi", "--session", "/s.jsonl"]);
  await toTerminal(io, at, ["my-pi", "--quiet"]);
  assert.deepEqual(f.runs, [
    ["pane.split", { direction: "right", pane: "pc", argv: ["/bin/sh", "-c", AFTER_HOST, "sh", "4242", "/w", "env", "HERDR_CHAT_HANDOFF=/h", "my-pi", "--quiet", "--session", "/s.jsonl"] }],
    ["t4-tabs.repin:t9:tn", undefined], ["pane.focus", { pane: "pn" }], ["pane.close", { pane: "pc" }],
  ]);
  assert.equal(f.resumed, 0);
});

test("as terminal: a pane that never shows keeps the chat and resumes its agent", async () => {
  const { f, io, at } = fixture(["claude", "--resume", "id"], false);
  await assert.rejects(toTerminal(io, at, null), /pane didn't appear/);
  assert.deepEqual(f.runs.map((r) => r[0]), ["pane.split"]);
  assert.equal(f.resumed, 1);
});

test("as terminal: no session resumes and opens nothing; the host refusing opens nothing", async () => {
  const none = fixture(null);
  await assert.rejects(toTerminal(none.io, none.at, null), /no session/);
  assert.deepEqual([none.f.runs, none.f.resumed], [[], 1]);
  const refused = fixture(["claude"]);
  refused.io.handoff = async () => { throw new Error("This chat has no session file to hand off"); };
  await assert.rejects(toTerminal(refused.io, refused.at, null), /no session file/);
  assert.deepEqual([refused.f.runs, refused.f.resumed], [[], 0]);
});

test("as terminal: the TUI starts only once the host has ended, in the chat's folder", async () => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "as-terminal-")));
  const host = spawn("sleep", ["30"]);
  const probe = `kill -0 ${host.pid} 2>/dev/null && echo alive || echo gone; pwd`;
  const tui = spawn("/bin/sh", ["-c", AFTER_HOST, "sh", String(host.pid), dir, "/bin/sh", "-c", probe]);
  let out = "";
  const ended = new Promise((resolve) => tui.on("exit", resolve));
  // The host ends only once the TUI's command is waiting: without the wait, the probe would find it alive.
  await new Promise<void>((resolve) => tui.stdout.on("data", (d) => { out += d; if (out.includes("\n")) resolve(); }));
  host.kill();
  assert.equal(await ended, 0);
  assert.deepEqual(out.trim().split("\n"), ["Waiting for the chat to close…", "gone", dir]);
  rmSync(dir, { recursive: true });
});
