// install/instructions.ts on scratch homes: the sub-agents note in the agents' instruction files, and back.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { ROOT } from "./harness.ts";

const INSTR = join(ROOT, "install", "instructions.ts");
function agentHomes(o: { pi?: string | null; claude?: string | null; codex?: string | null }) {
  const d = mkdtempSync(join(tmpdir(), "herdr-chat-instr-"));
  const env = { ...process.env, HOME: join(d, "home"), XDG_DATA_HOME: join(d, "data"), PI_CODING_AGENT_DIR: join(d, "pi"), CLAUDE_CONFIG_DIR: "", CODEX_HOME: "" };
  mkdirSync(join(d, "app", "data", "herdr-chat"), { recursive: true });
  const files = { pi: join(d, "pi", "AGENTS.md"), claude: join(d, "home", ".claude", "CLAUDE.md"), codex: join(d, "home", ".codex", "AGENTS.md") };
  for (const [k, f] of Object.entries(files)) {
    const v = o[k as keyof typeof o];
    if (v === undefined) continue; // not installed: no folder
    mkdirSync(join(f, ".."), { recursive: true });
    if (v !== null) writeFileSync(f, v);
  }
  const run = (cmd: string) => execFileSync(process.execPath, [INSTR, cmd, join(d, "app")], { encoding: "utf8", env });
  return { d, files, run };
}
const NOTE = /<!-- herdr-chat:subagents begin -->\n## Sub-agents in Herdr\n[^]*pi-chat "<task>"[^]*-- pi[^]*<!-- herdr-chat:subagents end -->\n$/;

test("sub-agents note: added for each installed agent (a missing file made), the same on a second install, byte-identical after uninstall", () => {
  const mine = "# My rules\n\nBe brief.\n";
  const a = agentHomes({ pi: mine, claude: null, codex: "" });
  const out = a.run("install");
  assert.match(out, /Pi: added the sub-agents note/);
  const pi = readFileSync(a.files.pi, "utf8");
  assert.ok(pi.startsWith(mine + "\n<!-- herdr-chat:subagents begin -->"), "after the person's text, a blank line between");
  assert.match(pi, NOTE);
  assert.ok(pi.split("\n").length <= mine.split("\n").length + 8, "short: under ~8 lines");
  assert.match(readFileSync(a.files.claude, "utf8"), /^<!-- herdr-chat:subagents begin -->/, "CLAUDE.md made in ~/.claude");
  assert.match(readFileSync(a.files.codex, "utf8"), /^<!-- herdr-chat:subagents begin -->/);
  const once = Object.values(a.files).map((f) => readFileSync(f, "utf8"));
  assert.match(a.run("install"), /up to date/);
  assert.deepEqual(Object.values(a.files).map((f) => readFileSync(f, "utf8")), once);

  a.run("uninstall");
  assert.equal(readFileSync(a.files.pi, "utf8"), mine);
  assert.ok(!existsSync(a.files.claude), "the file the install made goes");
  assert.equal(readFileSync(a.files.codex, "utf8"), "", "an empty file the person had stays, empty");
});

test("sub-agents note: an old block is replaced where it is (the person's text after it kept); an agent that isn't installed gets nothing", () => {
  const old = "top\n\n<!-- herdr-chat:subagents begin -->\nold words\n<!-- herdr-chat:subagents end -->\n\nmine after\n";
  const a = agentHomes({ pi: old }); // no ~/.claude, no ~/.codex
  const out = a.run("install");
  assert.match(out, /Claude Code: no .*\.claude \(not installed\)/);
  assert.match(out, /Codex: no .*\.codex \(not installed\)/);
  assert.ok(!existsSync(join(a.files.claude, "..")) && !existsSync(join(a.files.codex, "..")), "no folder made for them");
  const t = readFileSync(a.files.pi, "utf8");
  assert.ok(t.startsWith("top\n\n<!-- herdr-chat:subagents begin -->\n## Sub-agents in Herdr") && t.endsWith("<!-- herdr-chat:subagents end -->\n\nmine after\n"), t);
  a.run("uninstall");
  assert.equal(readFileSync(a.files.pi, "utf8"), "top\n\nmine after\n");
});

test("sub-agents note: uninstall touches only the current agents' files, never a path a copied record names", () => {
  const other = agentHomes({ pi: null, claude: null, codex: "" });
  other.run("install"); // the other home: its files carry the note, its record names them
  const theirs = Object.values(other.files).map((f) => readFileSync(f, "utf8"));
  const a = agentHomes({ pi: "# mine\n" });
  copyFileSync(join(other.d, "app", "data", "herdr-chat", "install-instructions.json"), join(a.d, "app", "data", "herdr-chat", "install-instructions.json"));
  a.run("uninstall");
  assert.deepEqual(Object.values(other.files).map((f) => readFileSync(f, "utf8")), theirs, "the other home's files are untouched");
  assert.equal(readFileSync(a.files.pi, "utf8"), "# mine\n");
});
