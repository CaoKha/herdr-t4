// Takes the sub-agents note older updates wrote out of this home's agent files, with the separator it added, so each is
// byte for byte what it was; a file made for the note goes. Once: the record in data/herdr-chat says what was added.
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const BEGIN = "<!-- herdr-chat:subagents begin -->";
const END = "<!-- herdr-chat:subagents end -->";

// The text without the block and the separator put before it (unknown: one blank line).
function removeBlock(text, sep) {
  const b = text.startsWith(BEGIN + "\n") ? 0 : text.indexOf("\n" + BEGIN + "\n") + 1;
  if (b === 0 && !text.startsWith(BEGIN + "\n")) return text;
  const e = text.indexOf("\n" + END, b);
  if (e < 0) return text;
  let end = e + 1 + END.length;
  if (text[end] === "\n") end++;
  const before = sep ?? (text.slice(0, b).endsWith("\n\n") ? "\n" : "");
  const start = before && text.slice(b - before.length, b) === before ? b - before.length : b;
  return text.slice(0, start) + text.slice(end);
}

const appHome = process.argv[2];
if (!appHome) {
  process.stderr.write("usage: node scripts/remove-subagents-note.mjs <app home>\n");
  process.exit(2);
}
const recFile = join(appHome, "data", "herdr-chat", "install-instructions.json");
let rec = { files: {} };
try { rec = JSON.parse(readFileSync(recFile, "utf8")); } catch {} // unreadable: each block goes with one blank line before it
const env = process.env, home = env.HOME || homedir();
// Pi's, Claude Code's, Codex's and omp's (Pi's where $PI_CODING_AGENT_DIR is set).
const files = new Set([
  join(env.PI_CODING_AGENT_DIR || join(home, ".pi", "agent"), "AGENTS.md"),
  join(env.CLAUDE_CONFIG_DIR || join(home, ".claude"), "CLAUDE.md"),
  join(env.CODEX_HOME || join(home, ".codex"), "AGENTS.md"),
  join(env.PI_CODING_AGENT_DIR || join(home, env.PI_CONFIG_DIR || ".omp", "agent"), "AGENTS.md"),
]);
try {
  for (const f of files) {
    if (!existsSync(f)) continue;
    const before = readFileSync(f, "utf8");
    const r = rec.files?.[f];
    const after = removeBlock(before, r?.sep);
    if (after === before) continue;
    // In place, not by rename: a file that is a symlink (into dotfiles) stays one.
    if (after === "" && r?.created) { rmSync(f); process.stdout.write(`removed ${f} (an update made it for the note)\n`); }
    else { writeFileSync(f, after); process.stdout.write(`took the sub-agents note out of ${f}\n`); }
  }
  rmSync(recFile);
} catch (e) {
  process.stderr.write(`${e.message}\n`);
  process.exit(1);
}
