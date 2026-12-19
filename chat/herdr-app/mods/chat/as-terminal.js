// Continue as terminal (Herdr T4's menu, `chat.to-terminal:<chat>`): the agent's terminal UI on this chat's
// session takes the chat's pane for good, unlike /tui's dialog that comes back to the chat.

// The TUI starts once the host has exited (closing the chat's pane ends it, host/panewatch.ts), so two processes
// never write one session.
export const AFTER_HOST = `pid=$1 dir=$2; shift 2
echo "Waiting for the chat to close…"
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
cd "$dir" && exec "$@"`;

/**
 * `io`: `handoff()` (the host's op: it stops the agent and names the TUI's argv), `resume()`, and Herdr's `run`, `panes`
 * and `sleep(ms)`. `at`: the chat's pane, its host's pid and terminal, and the chat's folder. `program`: settings' `<agent>.tui`, or null.
 * A failure once the agent has stopped resumes it, so the chat keeps working.
 */
export async function toTerminal(io, at, program) {
  const d = await io.handoff();
  try {
    if (!d?.argv?.length) throw new Error("this chat has no session yet");
    const argv = program ? withProgram(d.argv, program) : d.argv;
    const before = new Set(io.panes().map((p) => p.pane));
    io.run("pane.split", { direction: "right", pane: at.pane.pane, argv: ["/bin/sh", "-c", AFTER_HOST, "sh", String(at.pid), at.cwd, ...argv] });
    let mine = null;
    for (let i = 0; i < 50 && !mine; i++) {
      mine = io.panes().find((p) => !before.has(p.pane) && p.tab === at.pane.tab && p.terminal);
      if (!mine) await io.sleep(100);
    }
    if (!mine) throw new Error("the terminal's pane didn't appear");
    // The agent's pin (Herdr T4's) moves while the host's terminal still runs: once it ends, the pin would be dropped.
    if (at.host) io.run(`t4-tabs.repin:${at.host}:${mine.terminal}`);
    io.run("pane.focus", { pane: mine.pane });
    io.run("pane.close", { pane: at.pane.pane });
  } catch (e) {
    io.resume();
    throw e;
  }
}

// An argv with its program replaced (settings `<agent>.tui`), keeping an
// `env K=V…` prefix (Pi's hand-off: `env HERDR_CHAT_HANDOFF=… pi --session <f>`).
export function withProgram(argv, prog) {
  let i = 0;
  if (/(^|\/)env$/.test(argv[0] ?? "")) {
    i = 1;
    while (i < argv.length && /^[A-Za-z_][A-Za-z0-9_]*=/.test(argv[i])) i++;
  }
  return [...argv.slice(0, i), ...prog, ...argv.slice(i + 1)];
}
