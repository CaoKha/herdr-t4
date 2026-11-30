// Continue on another machine: a Claude Code agent stops here and resumes there with its conversation and its git work.
// One copy stays live: the agent stops before its work is packed, and starts again here if landing there fails.

// Where Claude Code keeps a folder's conversations: its real path, every character but a letter or digit a dash.
const PROJECTS = `projects() { printf '%s/.claude/projects/%s' "$HOME" "$(cd "$1" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"; }`;
const FAIL = `fail() { printf '%s\\n' "$*" >&2; exit 1; }`;
const HC = `command -v hc >/dev/null 2>&1 || PATH=$HOME/.local/bin:$PATH`;

// $1 Claude Code's pid: its own record names the conversation and the folder it started in.
const SESSION = `cat "$HOME/.claude/sessions/$1.json"`;

// $1 folder: the repository it is in, as "branch\\norigin". Read before stopping, so a move that can't happen leaves it running.
const INFO = `${FAIL}
cd "$1" 2>/dev/null || fail "$1 no longer exists."
git rev-parse --show-toplevel >/dev/null 2>&1 || fail "$1 isn't in a git repository."
branch=$(git symbolic-ref -q --short HEAD) || fail "HEAD is detached: check out a branch first."
origin=$(git remote get-url origin 2>/dev/null) || fail "The repository has no origin remote."
printf '%s\\n' "$branch" "$origin"`;

// Each argument a folder: "folder<TAB>git common dir<TAB>origin" for every one that is a checkout.
const CHECKOUTS = `for f; do
  common=$(git -C "$f" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || continue
  url=$(git -C "$f" remote get-url origin 2>/dev/null) || continue
  printf '%s\\t%s\\t%s\\n' "$f" "$common" "$url"
done`;

// $1 pid. Waits up to 5s for it to end; never kills harder, so a conversation is never cut mid-write.
const STOP = `kill -TERM "$1" 2>/dev/null || exit 0
i=0; while kill -0 "$1" 2>/dev/null; do i=$((i + 1)); [ "$i" -lt 50 ] || { echo "Claude Code didn't stop." >&2; exit 1; }; sleep 0.1; done`;

// $1 folder, $2 conversation id. Packs into a new folder, printed with branch, tip, the conversation id (empty: none yet) and
// the folder's path in the repository: the conversation, commits no remote has as a bundle, and uncommitted work (untracked
// files too, ignored ones not) as a patch from a private index, so the person's staging is untouched and nothing is
// committed or signed. Claude Code writes a conversation at its first message, so a new one has nothing to carry.
const PACK = `set -eu
${FAIL}
${PROJECTS}
cd "$1"
rel=$(git rev-parse --show-prefix)
cd "$(git rev-parse --show-toplevel)"
branch=$(git symbolic-ref -q --short HEAD) || fail "HEAD is detached: check out a branch first."
tip=$(git rev-parse HEAD)
src=$(projects "$1")
out=$(mktemp -d "\${TMPDIR:-/tmp}/herdr-continue.XXXXXX")
id=
if [ -f "$src/$2.jsonl" ]; then
  id=$2
  mkdir "$out/claude"
  cp "$src/$2.jsonl" "$out/claude/"
  [ ! -d "$src/$2" ] || cp -R "$src/$2" "$out/claude/"
fi
if [ -n "$(git rev-list -n 1 HEAD --not --remotes)" ]; then
  git bundle create "$out/commits.bundle" "refs/heads/$branch" --not --remotes >/dev/null 2>&1 || fail "Couldn't pack $branch's unpushed commits."
fi
GIT_INDEX_FILE="$out/index" git read-tree HEAD
GIT_INDEX_FILE="$out/index" git add -A
GIT_INDEX_FILE="$out/index" git diff --cached --binary HEAD > "$out/work.patch"
rm -f "$out/index"
[ -s "$out/work.patch" ] || rm -f "$out/work.patch"
printf '%s\\n' "$out" "$branch" "$tip" "$id" "$rel"`;

// $1 the packed folder: sends it whole as a tar stream.
const SEND = `cd "$1" && tar -cf - .`;

// Reads that stream. $1 a checkout of the repository, $2 branch, $3 tip, $4 the new worktree's path, $5 the folder's path in
// the repository, $6 conversation id (empty: none). The branch there moves to the tip when that loses nothing: every commit
// it has is in the tip or on a remote, as a copy left from before a rebase. One with commits found nowhere else, or checked
// out with changes, is refused. Any failing step undoes the ones before. Prints the folder to resume in.
const LAND = `set -eu
${FAIL}
${PROJECTS}
br=$2 tip=$3 wt=$4 rel=$5 id=$6
case $wt in "~") wt=$HOME ;; "~/"*) wt=$HOME/\${wt#"~/"} ;; esac
in=$(mktemp -d "\${TMPDIR:-/tmp}/herdr-continue.XXXXXX")
trap 'rm -rf "$in"' EXIT
tar -C "$in" -xf - 2>/dev/null || fail "The agent's work didn't arrive whole."
[ -z "$id" ] || [ -f "$in/claude/$id.jsonl" ] || fail "The agent's work didn't arrive whole."
cd "$1"
if [ -f "$in/commits.bundle" ]; then
  ref=refs/herdr-continue/$tip
  git fetch -q "$in/commits.bundle" "+refs/heads/$br:$ref" 2>/dev/null \\
    || { git fetch -q origin 2>/dev/null && git fetch -q "$in/commits.bundle" "+refs/heads/$br:$ref" 2>/dev/null; } \\
    || fail "$br's unpushed commits build on commits this checkout and origin don't have."
  git update-ref -d "$ref"
fi
git cat-file -e "$tip^{commit}" 2>/dev/null || git fetch -q origin 2>/dev/null || true
git cat-file -e "$tip^{commit}" 2>/dev/null || fail "$br's last commit isn't here or on origin."
old=$(git rev-parse -q --verify "refs/heads/$br" || true)
if [ -n "$old" ] && [ -n "$(git rev-list -n 1 "$old" --not "$tip" --remotes)" ]; then
  fail "$br has commits here that are neither in the agent's copy nor on a remote. Push or merge them, then continue again."
fi
at=$(git worktree list --porcelain | awk -v want="branch refs/heads/$br" '/^worktree /{w=substr($0,10)} $0==want{print w; exit}')
if [ -n "$at" ]; then
  [ -z "$(git -C "$at" status --porcelain)" ] || fail "$br is checked out at $at with uncommitted changes."
  [ "$old" = "$tip" ] || git -C "$at" reset -q --keep "$tip" 2>/dev/null || fail "Couldn't move $br to the agent's copy at $at."
  undo() { [ "$old" = "$tip" ] || git -C "$at" reset -q --hard "$old"; }
  wt=$at
else
  [ ! -e "$wt" ] || fail "$wt already exists."
  mkdir -p "$(dirname "$wt")"
  if [ -n "$old" ]; then
    git update-ref "refs/heads/$br" "$tip" "$old"
    git worktree add -q "$wt" "$br" 2>/dev/null || { git update-ref "refs/heads/$br" "$old"; fail "Couldn't check out $br at $wt."; }
    undo() { git worktree remove --force "$wt"; git update-ref "refs/heads/$br" "$old"; }
  else
    git worktree add -q -b "$br" "$wt" "$tip" 2>/dev/null || fail "Couldn't check out $br at $wt."
    git branch -q --set-upstream-to="origin/$br" "$br" 2>/dev/null || true
    undo() { git worktree remove --force "$wt"; git branch -q -D "$br"; }
  fi
fi
if [ -f "$in/work.patch" ]; then
  git -C "$wt" apply --binary "$in/work.patch" 2>/dev/null || { undo; fail "The uncommitted changes don't apply on $br at $wt."; }
fi
cwd=$(cd "$wt\${rel:+/\${rel%/}}" && pwd -P)
if [ -n "$id" ]; then
  dst=$(projects "$cwd")
  mkdir -p "$dst"
  cp -R "$in/claude/." "$dst/"
fi
printf '%s\\n' "$cwd"`;

// $1 the source folder, $2 the packed folder, $3 where it went. The work now lives there: stash it here (git stash list
// brings it back), so this checkout is clean for the branch to come back to.
const SETTLE = `cd "$1" && if [ -f "$2/work.patch" ]; then git stash push -q -u -m "Continued on $3"; fi; rm -rf "$2"`;

// $1 terminal, $2 folder, $3 conversation id. Runs on the agent's machine: hc tags a send from another machine as a message,
// which a shell can't run.
const RESTART = `${PROJECTS}
${HC}
c=claude; [ ! -f "$(projects "$2")/$3.jsonl" ] || c="claude --resume $3"
hc send "$1" "$c"`;

// Runs here: $1 source machine, $2 target ("" this computer), $3 send script, $4 its folder, $5 land script, then its arguments.
const PIPE = `${HC}
s=$1 t=$2 send=$3 dir=$4 land=$5; shift 5
if [ -n "$s" ]; then hc exec --on "$s" sh -c "$send" sh "$dir"; else sh -c "$send" sh "$dir"; fi |
if [ -n "$t" ]; then hc exec -i --on "$t" sh -c "$land" sh "$@"; else sh -c "$land" sh "$@"; fi`;

const lastLine = (text) => (text ?? "").trim().split(/\r?\n/).pop()?.trim() ?? "";
const originKey = (url) => url.trim().toLowerCase().replace(/^[a-z+]+:\/\//, "").replace(/^[^@/]+@/, "").replace(/:(?!\d)/, "/").replace(/\.git\/?$/, "").replace(/\/$/, "");
const machineName = (m) => m ?? "this computer";

// The agents being moved, so a second pick while one runs does nothing.
const moving = new Set();

/**
 * Moves `address` (a top-level Claude Code agent) to machine `to` (null: this computer). Reports through notify.
 * @param {any} core exec, hc, run, notify, spaces, agents, settings, projects (t3.projects)
 */
export async function continueAgent(core, address, to) {
  const { exec, hc, run, notify, spaces, agents, settings, projects } = core;
  const warn = (title, body) => { notify({ title, body, level: "warning" }); };
  const a = agents().find((x) => x.address === address);
  const from = spaces().find((s) => s.id === a?.space)?.machine ?? null;
  if (!a || a.app !== "claude-code") return warn("Can't continue elsewhere", "Only a Claude Code agent can continue on another machine.");
  if (from === to) return;
  if (a.status === "working" || a.status === "blocked") return warn("Wait until it stops", `${a.tab_name || "The agent"} can continue on ${machineName(to)} once it isn't working.`);
  if (moving.has(address)) return;
  moving.add(address);
  const sh = async (on, script, args, timeout = 30000) => {
    const r = await exec("sh", ["-c", script, "sh", ...args], { on, timeout });
    if (r.code !== 0) throw new Error(lastLine(r.stderr) || `Stopped with code ${r.code}.`);
    return r.stdout;
  };
  let stopped = null, packed = null;
  try {
    const got = await hc(["get", address, "--json"]);
    const k = got.code === 0 ? JSON.parse(got.stdout) : null, pid = k?.foreground?.pid;
    if (!pid || pid === k.pid) throw new Error("Claude Code isn't running in it any more.");
    const session = JSON.parse(await sh(from, SESSION, [String(pid)]).catch(() => { throw new Error("Claude Code didn't say which conversation it holds."); }));
    const [branch, origin] = (await sh(from, INFO, [session.cwd])).trim().split("\n");
    // A checkout of the same repository there: a space's folder or a remembered Project's.
    const folders = [...new Set([
      ...spaces().filter((s) => (s.machine ?? null) === to && s.folder).map((s) => s.folder),
      ...(projects() ?? []).filter((p) => (p.machine ?? null) === to && p.folder).map((p) => p.folder),
    ])];
    const hit = (folders.length ? (await sh(to, CHECKOUTS, folders)).trim().split("\n") : [])
      .map((line) => line.split("\t")).find((f) => f.length === 3 && originKey(f[2]) === originKey(origin));
    const repo = (origin.replace(/\.git\/?$/, "").split(/[/:]/).pop()) || "repository";
    if (!hit) throw new Error(`No checkout of ${repo} on ${machineName(to)}. Open one there first.`);
    const main = hit[1].replace(/\/\.git\/?$/, ""), dir = settings()?.worktrees?.directory || "~/.herdr/worktrees";
    const worktree = `${dir.replace(/\/$/, "")}/${main.split("/").pop().replace(/\.git$/, "")}/${branch.replaceAll("/", "-")}`;
    notify({ title: `Continuing on ${machineName(to)}`, body: `${a.tab_name || "The agent"} stops here and resumes there.`, level: "info" });
    await sh(from, STOP, [String(pid)]);
    stopped = [address.split("/").pop(), session.cwd, session.sessionId];
    const [out, br, tip, talk, rel] = (await sh(from, PACK, [session.cwd, session.sessionId])).replace(/\n$/, "").split("\n");
    packed = out;
    const landed = lastLine(await sh(null, PIPE, [from ?? "", to ?? "", SEND, out, LAND, hit[0], br, tip, worktree, rel ?? "", talk], 600000));
    await sh(from, SETTLE, [session.cwd, out, machineName(to)]).catch(() => {});
    packed = null;
    const argv = talk ? ["claude", "--resume", talk] : ["claude"];
    const there = spaces().find((s) => (s.machine ?? null) === to && s.folder === landed);
    if (there) run("tab.new", { space: there.id, folder: landed, argv, focus: true });
    else run("space.new", { machine: to ?? "", folder: landed, argv, focus: true });
  } catch (e) {
    if (packed) await sh(from, 'rm -rf "$1"', [packed]).catch(() => {});
    // It stopped here: start it again where it was, as it was.
    if (stopped) await sh(from, RESTART, stopped).catch(() => {});
    // It may have stopped and started again in the same pane, which reads as nothing happening: say why, and leave it up.
    const reason = e?.message ?? String(e);
    notify({ title: `Couldn't continue on ${machineName(to)}`, body: stopped ? `${reason} It's running here again.` : reason, level: "error", timeout: 30000 });
  } finally {
    moving.delete(address);
  }
}
