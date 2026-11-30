// A program the person installed (installed.js): Herdr's PATH first, else the one an interactive login shell has, looked up
// once and kept; another machine's runs as exec does.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ran = [];
let onPath = "";
const SHIM = "/Users/me/.local/share/mise/shims/gh";
const exec = async (cmd, args, o = {}) => {
  ran.push({ cmd, args, on: o.on ?? null });
  if (cmd === "gh" && !o.on) throw new Error("No such file or directory");
  if (cmd === "printenv") return { code: 0, stdout: "/bin/zsh\n" };
  if (cmd === "/bin/zsh") return { code: 0, stdout: `welcome\n${onPath}` };
  return { code: 0, stdout: "ok" };
};
const ctx = vm.createContext({ exec, Map, Promise });
vm.runInContext(`${fs.readFileSync(path.join(__dirname, "installed.js"), "utf8").replace(/^import [^;]*;\r?\n/gm, "").replace(/^export /gm, "")}
globalThis.execInstalled = execInstalled;`, ctx);
const { execInstalled } = ctx;
const cmds = () => ran.splice(0).map((r) => r.cmd);

(async () => {
  await assert.rejects(execInstalled("gh", ["api", "user"]), /No such file/, "on neither PATH: exec's own rejection");
  assert.deepEqual(cmds(), ["gh", "printenv", "/bin/zsh"]);

  onPath = SHIM;
  assert.deepEqual(await Promise.all([execInstalled("gh", ["a"]), execInstalled("gh", ["b"])]).then((r) => r.map((x) => x.stdout)), ["ok", "ok"]);
  assert.equal((await execInstalled("gh", ["c"])).stdout, "ok");
  assert.deepEqual(cmds(), ["gh", "gh", "printenv", "/bin/zsh", SHIM, SHIM, SHIM], "one lookup for calls at once, then straight to its path");

  assert.equal((await execInstalled("jin.review", ["-d"])).stdout, "ok");
  assert.deepEqual(cmds(), ["jin.review"], "on Herdr's PATH: no lookup");
  await execInstalled("gh", ["x"], { on: "vps" });
  assert.deepEqual(JSON.parse(JSON.stringify(ran.splice(0))), [{ cmd: "gh", args: ["x"], on: "vps" }], "another machine: as exec does");
  console.log("ok: installed: Herdr's PATH, else a terminal's, looked up once");
})().catch((e) => { console.error(e); process.exit(1); });
