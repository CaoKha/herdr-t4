// A program the person installed themselves (gh, jin.review). Herdr's exec gets a login shell's PATH, without what ~/.zshrc
// adds (mise, asdf, bun's global bin), so one not found there is looked up in an interactive login shell, as a terminal has it.
import { exec } from "herdr";

const PROGRAM = /^[A-Za-z0-9._-]+$/;
const installedAt = new Map(), lookups = new Map();

/** `cmd`'s path in an interactive login shell, or null; startup files may print first, so the last line. */
async function whereInstalled(cmd) {
  const sh = await exec("printenv", ["SHELL"], { timeout: 5000 }).catch(() => null);
  const shell = (sh?.code === 0 && sh.stdout.trim()) || "/bin/sh";
  const r = await exec(shell, ["-lic", `printf "\\n%s" "$(command -v ${cmd})"`], { timeout: 5000 }).catch(() => null);
  const path = r?.code === 0 ? r.stdout.split("\n").pop().trim() : "";
  return path.startsWith("/") ? path : null;
}

/**
 * exec of `cmd` on this computer by Herdr's PATH, else by the one a terminal has, looked up once for calls at the same time and
 * kept for the run. Another machine (`on`) runs it as exec does. Rejects as exec does when neither finds it.
 * @param {string} cmd @param {string[]} args @param {{ cwd?: string; on?: string | null; timeout?: number }} [o]
 */
export async function execInstalled(cmd, args, o = {}) {
  if (o.on || !PROGRAM.test(cmd)) return exec(cmd, args, o);
  try { return await exec(installedAt.get(cmd) ?? cmd, args, o); }
  catch (e) {
    if (!lookups.has(cmd)) lookups.set(cmd, whereInstalled(cmd).finally(() => lookups.delete(cmd)));
    const path = await lookups.get(cmd);
    if (!path) { installedAt.delete(cmd); throw e; }
    installedAt.set(cmd, path);
    return exec(path, args, o);
  }
}
