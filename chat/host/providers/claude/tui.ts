// A Claude Code TUI's session: Claude Code registers each live process in
// <config>/sessions/<pid>.json ({pid, sessionId, cwd}); the transcript is
// written once the session has a message.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { codeModeSession, configDir, sessionPath } from "./sessions.ts";
import { processTree } from "../../process.ts";
import type { TuiQuery, TuiSession } from "../tui.ts";

function transcriptAnywhere(id: string): string | null {
  const root = join(configDir(), "projects");
  let dirs: string[];
  try {
    dirs = readdirSync(root);
  } catch {
    return null;
  }
  return dirs.map((d) => join(root, d, `${id}.jsonl`)).find((f) => existsSync(f)) ?? null;
}

export function claudeTuiSession(q: TuiQuery): TuiSession {
  for (const pid of processTree(q.pid)) {
    let r: Record<string, any>;
    try {
      r = JSON.parse(readFileSync(join(configDir(), "sessions", `${pid}.json`), "utf8"));
    } catch {
      continue;
    }
    if (typeof r?.sessionId !== "string") continue;
    // Where this folder's encoding puts it, else in another project folder; in none, it has no message yet.
    const here = sessionPath(typeof r.cwd === "string" ? r.cwd : q.cwd, r.sessionId);
    const file = existsSync(here) ? here : transcriptAnywhere(r.sessionId);
    if (!file) return { session: null };
    // Before the TUI is stopped: the chat's `claude -p --resume` would be refused.
    if (codeModeSession(file)) throw new Error("this Claude Code session runs in Code Mode, which Claude Code resumes only in its terminal for now: keep it there");
    return { session: file };
  }
  throw new Error("Claude Code didn't register this process (no ~/.claude/sessions/<pid>.json)");
}
