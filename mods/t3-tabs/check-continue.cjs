// Continue on: real git and the real shell steps between two homes standing for two machines, `hc exec --on` faked by a
// script that runs the command in the other home, and `hc send` by one that records the machine it ran on.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const vm = require("node:vm");
const { execFile, execFileSync } = require("node:child_process");
const kit = require("./check-kit.js");
const read = file => fs.readFileSync(path.join(__dirname, file), "utf8");
const scope = {};
vm.runInNewContext(kit.bundle(read, "continue.js") + "\nglobalThis.continueAgent = continueAgent;", scope);

const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "t3-continue-")));
const homes = { here: path.join(root, "here"), box: path.join(root, "box") };
const bin = path.join(root, "bin");
fs.mkdirSync(bin);
const sends = path.join(root, "sent");
fs.writeFileSync(path.join(bin, "hc"), `#!/bin/sh
if [ "$1" = send ]; then printf '%s\\t%s\\t%s\\n' "$(basename "$HOME")" "$2" "$3" >> ${sends}; exit 0; fi
[ "$1" = exec ] || exit 2; shift
[ "$1" = -i ] && shift
[ "$1" = --on ] || exit 2
HOME=${root}/$2; shift 2
export HOME; exec "$@"
`, { mode: 0o755 });
const env = (on) => ({ ...process.env, HOME: homes[on ?? "here"], PATH: `${bin}:${process.env.PATH}`, GIT_CONFIG_NOSYSTEM: "1",
  GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t" });
const git = (cwd, ...args) => execFileSync("git", ["-c", "commit.gpgsign=false", ...args], { cwd, env: env(), encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
const status = (cwd) => execFileSync("git", ["status", "--porcelain"], { cwd, encoding: "utf8" }).split("\n").filter(Boolean).sort();
const write = (file, text) => { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, text); };
const conversations = (home, folder) => path.join(home, ".claude/projects", folder.replace(/[^A-Za-z0-9]/g, "-"));
// A process standing for Claude Code, orphaned so the system reaps it once it ends.
const claude = () => Number(execFileSync("sh", ["-c", "sleep 60 >/dev/null 2>&1 & echo $!"], { encoding: "utf8" }));
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };

// origin, this computer's clone on feat/x and the box's clone on main.
const origin = path.join(root, "origin.git");
git(root, "init", "-q", "--bare", "-b", "main", origin);
const mine = path.join(homes.here, "work/app"), theirs = path.join(homes.box, "dev/app");
git(root, "clone", "-q", origin, mine);
write(path.join(mine, "a.txt"), "a\n"); write(path.join(mine, "old.txt"), "old\n"); write(path.join(mine, ".gitignore"), ".env\n");
fs.mkdirSync(path.join(mine, "src"));
write(path.join(mine, "src/keep.txt"), "keep\n");
git(mine, "add", "-A"); git(mine, "commit", "-q", "-m", "base"); git(mine, "push", "-q", "origin", "main");
git(root, "clone", "-q", origin, theirs);
git(mine, "switch", "-q", "-c", "feat/x");
write(path.join(mine, "b.txt"), "b\n"); git(mine, "add", "b.txt"); git(mine, "commit", "-q", "-m", "unpushed");
const tip = git(mine, "rev-parse", "HEAD");
write(path.join(mine, "a.txt"), "a changed\n"); fs.unlinkSync(path.join(mine, "old.txt"));
write(path.join(mine, "new.txt"), "new\n"); write(path.join(mine, ".env"), "SECRET=1\n");
git(mine, "add", "a.txt");

function fixture({ agentSpace = "s0", address = "t1", status = "idle", app = "claude-code", pid, sessionHome = homes.here, cwd, id = "c0ffee" } = {}) {
  const sp = [
    { id: "s0", machine: null, folder: mine, tabs: [] },
    { id: "s1", machine: "box", folder: theirs, tabs: [] },
  ];
  if (pid) write(path.join(sessionHome, ".claude/sessions", `${pid}.json`), JSON.stringify({ pid, sessionId: id, cwd }));
  const runs = [], notes = [];
  fs.rmSync(sends, { force: true });
  const sent = () => fs.existsSync(sends) ? fs.readFileSync(sends, "utf8").trim().split("\n").map((l) => l.split("\t")) : [];
  const core = {
    spaces: () => sp,
    agents: () => [{ address, space: agentSpace, app, status, tab_name: "fix login" }],
    settings: () => ({}),
    projects: () => [],
    run: (name, args) => runs.push([name, args]),
    notify: (n) => notes.push(n),
    hc: async (args) => {
      assert.equal(args[0], "get");
      return { code: 0, stdout: JSON.stringify({ pid: 1, foreground: { pid } }) };
    },
    exec: (command, args, { on }) => new Promise((resolve) => {
      execFile(command, args, { env: env(on), cwd: homes[on ?? "here"], maxBuffer: 1 << 24 }, (e, stdout, stderr) =>
        resolve({ code: e ? (typeof e.code === "number" ? e.code : 1) : 0, stdout, stderr }));
    }),
  };
  return { core, runs, notes, sent, sp };
}

(async () => {
  // Refused before anything runs: busy, or not Claude Code.
  for (const [opts, title] of [[{ status: "working" }, "Wait until it stops"], [{ app: "codex" }, "Can't continue elsewhere"]]) {
    const f = fixture(opts);
    let ran = false;
    f.core.exec = async () => { ran = true; return { code: 0, stdout: "", stderr: "" }; };
    await scope.continueAgent(f.core, "t1", "box");
    assert.equal(f.notes[0].title, title);
    assert.equal(ran, false, "nothing runs for an agent that can't move");
  }

  // A branch there with a commit found nowhere else: refused, nothing left there, and the agent starts again here with its
  // work untouched, saying so.
  git(theirs, "switch", "-q", "-c", "feat/x");
  write(path.join(theirs, "c.txt"), "c\n"); git(theirs, "add", "c.txt"); git(theirs, "commit", "-q", "-m", "theirs");
  const theirTip = git(theirs, "rev-parse", "HEAD");
  git(theirs, "switch", "-q", "main");
  {
    const pid = claude(), before = status(mine);
    write(path.join(conversations(homes.here, mine), "c0ffee.jsonl"), '{"type":"user","message":"first"}\n');
    const f = fixture({ pid, cwd: mine });
    await scope.continueAgent(f.core, "t1", "box");
    const error = f.notes.find((n) => n.level === "error");
    assert.match(error?.body ?? "", /feat\/x has commits here .* It's running here again\.$/);
    assert.equal(git(theirs, "rev-parse", "feat/x"), theirTip, "their branch stays where it was");
    assert.equal(fs.existsSync(path.join(homes.box, ".herdr")), false, "no worktree is left there");
    assert.deepEqual(status(mine), before, "the work here is untouched");
    assert.equal(git(mine, "stash", "list"), "");
    assert.deepEqual(f.sent(), [["here", "t1", "claude --resume c0ffee"]], "it starts again where it was");
    assert.deepEqual(kit.plain(f.runs), []);
  }
  // Once that commit is on a remote, their branch is a stale copy (as one left from before a rebase): the move below
  // takes it to the agent's tip, losing nothing.
  git(theirs, "push", "-q", "origin", "feat/x:pr-1");

  // The move: the unpushed commit, staged and unstaged edits, a deletion and a new file arrive in a new worktree there,
  // ignored files stay, the conversation goes with them, and this checkout is left clean with its work stashed. Reached
  // through a symlink, as macOS's /var is: Claude Code files conversations by the real path.
  const wt = path.join(homes.box, ".herdr/worktrees/app/feat-x");
  {
    const pid = claude();
    write(path.join(conversations(homes.here, mine), "c0ffee/subagents/s.jsonl"), "{}\n");
    const linked = path.join(root, "linked");
    fs.symlinkSync(mine, linked);
    const f = fixture({ pid, cwd: linked });
    await scope.continueAgent(f.core, "t1", "box");
    assert.deepEqual(f.notes.filter((n) => n.level === "error"), []);
    assert.equal(alive(pid), false, "the agent here stopped");
    assert.deepEqual(kit.plain(f.runs), [["space.new", { machine: "box", folder: wt, argv: ["claude", "--resume", "c0ffee"], focus: true }]]);
    assert.equal(git(wt, "rev-parse", "HEAD"), tip);
    assert.equal(git(theirs, "rev-parse", "feat/x"), tip, "their stale branch moved to the agent's tip");
    assert.equal(git(wt, "branch", "--show-current"), "feat/x");
    assert.deepEqual(status(wt), [" D old.txt", " M a.txt", "?? new.txt"]);
    assert.equal(fs.existsSync(path.join(wt, ".env")), false, "ignored files stay behind");
    assert.equal(fs.readFileSync(path.join(conversations(homes.box, wt), "c0ffee.jsonl"), "utf8"), '{"type":"user","message":"first"}\n');
    assert.ok(fs.existsSync(path.join(conversations(homes.box, wt), "c0ffee/subagents/s.jsonl")));
    assert.deepEqual(status(mine), [], "this checkout is clean");
    assert.match(git(mine, "stash", "list"), /Continued on box/);
    assert.equal(git(mine, "rev-parse", "feat/x"), tip);
    assert.deepEqual(fs.readdirSync(os.tmpdir()).filter((n) => n.startsWith("herdr-continue.")), [], "no packed folder is left");
  }

  // And back from a subfolder: the branch is checked out and clean here, so it lands in this checkout, and the newer
  // conversation replaces the older copy.
  {
    write(path.join(wt, "src/more.txt"), "more\n");
    const pid = claude(), sub = path.join(wt, "src");
    write(path.join(conversations(homes.box, sub), "c0ffee.jsonl"), '{"type":"user","message":"later"}\n');
    const f = fixture({ agentSpace: "s1", address: "box/t2", pid, sessionHome: homes.box, cwd: sub });
    await scope.continueAgent(f.core, "box/t2", null);
    assert.deepEqual(f.notes.filter((n) => n.level === "error"), []);
    assert.deepEqual(kit.plain(f.runs), [["space.new", { machine: "", folder: path.join(mine, "src"), argv: ["claude", "--resume", "c0ffee"], focus: true }]]);
    assert.deepEqual(status(mine), [" D old.txt", " M a.txt", "?? new.txt", "?? src/more.txt"]);
    assert.equal(fs.readFileSync(path.join(conversations(homes.here, path.join(mine, "src")), "c0ffee.jsonl"), "utf8"), '{"type":"user","message":"later"}\n');
    assert.deepEqual(status(wt), [], "the worktree there is left clean");
  }

  // A checkout with uncommitted changes where the branch is checked out is refused.
  {
    write(path.join(wt, "d.txt"), "d\n");
    const pid = claude();
    const f = fixture({ pid, cwd: mine });
    await scope.continueAgent(f.core, "t1", "box");
    assert.match(f.notes.find((n) => n.level === "error")?.body ?? "", /checked out at .* with uncommitted changes/);
    assert.ok(status(mine).includes(" M a.txt"), "the work here stays");
  }

  // A new conversation (no file until its first message) refused on the box: Claude Code starts afresh in the box's own
  // terminal.
  {
    const pid = claude();
    const f = fixture({ agentSpace: "s1", address: "box/t2", pid, sessionHome: homes.box, cwd: wt, id: "new0" });
    await scope.continueAgent(f.core, "box/t2", null);
    assert.match(f.notes.find((n) => n.level === "error")?.body ?? "", /checked out at .* with uncommitted changes/);
    assert.deepEqual(f.sent(), [["box", "t2", "claude"]]);
  }

  // Once here is clean, it moves with its work and starts afresh, with no conversation to carry.
  {
    git(mine, "stash", "push", "-q", "-u");
    const pid = claude();
    const f = fixture({ agentSpace: "s1", address: "box/t2", pid, sessionHome: homes.box, cwd: wt, id: "new0" });
    await scope.continueAgent(f.core, "box/t2", null);
    assert.deepEqual(f.notes.filter((n) => n.level === "error"), []);
    assert.deepEqual(kit.plain(f.runs), [["tab.new", { space: "s0", folder: mine, argv: ["claude"], focus: true }]]);
    assert.deepEqual(status(mine), ["?? d.txt"]);
    assert.equal(fs.existsSync(path.join(conversations(homes.here, mine), "new0.jsonl")), false);
  }

  fs.rmSync(root, { recursive: true, force: true });
  console.log("check-continue: ok");
})().catch((e) => { console.error(e); process.exit(1); });
