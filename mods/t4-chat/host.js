// A chat's host (packages/chat-host/): its registry entry, and starting it. The host writes the entry and keeps it; this only reads.
import { appHome, hc, readTextFile, terminals } from "herdr";

/** How long a start may take before the pane gives up on it, and how long terminals() may take to list its terminal. */
const START_WITHIN = 15000;
const LISTED_WITHIN = 8000;

/** Where the hosts keep their registry and locks, and update.sh their builds. */
const state = () => `${appHome()}/data/herdr-t4`;

/** Where the chat's host keeps tool `item`'s whole output while it runs (packages/chat-host/src/host/outputs.rs). */
export const outputPath = (chat, item) => `${state()}/chats/${chat}.out/${item}.txt`;

/** The chat's registry entry, or null when no host ever ran it. `port` and `token` are set while its host runs. */
export async function registry(chat) {
  try {
    return JSON.parse((await readTextFile(`${state()}/chats/${chat}.json`)) ?? "null");
  } catch {
    return null;
  }
}

/** The host update built. */
export const hostProgram = () => `${state()}/chat-host/current/t4-chat-host`;

/**
 * Starts the chat's host as a background terminal labelled with the chat: its address, or throws with hc's error.
 * `session` continues that conversation, once process `afterPid` (its terminal UI) has ended.
 */
export async function start({ chat, agent, cwd, session = null, afterPid = null }) {
  const host = hostProgram();
  // The agent's path as update found it: the terminal hc starts may lack the login PATH.
  const program = await readTextFile(`${state()}/chat-host/agents.json`).then((t) => JSON.parse(t ?? "{}")[agent], () => null);
  const r = await hc(["run", "--bg", "--json", "--no-parent", "--cwd", cwd, "--label", `t4-chat.chat=${chat}`,
    "--", host, "serve", "--chat", chat, "--agent", agent, ...(program ? ["--program", program] : []), "--cwd", cwd, "--state-dir", state(),
    ...(session ? ["--session", session] : []), ...(afterPid ? ["--after-pid", String(afterPid)] : [])]);
  if (r.code !== 0) throw new Error((r.stderr || r.stdout).trim() || `hc run: exit ${r.code}`);
  return JSON.parse(r.stdout).address;
}

/** Runs `$3…` in folder `$2` once process `$1` (the chat's host) has ended, so two programs never write one session. */
export const AFTER_HOST = `pid=$1 dir=$2; shift 2
echo "Waiting for the chat to close…"
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
cd "$dir" && exec "$@"`;

/** Whether the terminal at `address` still runs the host of `chat`: a core restart reuses addresses. */
export const runsHost = (address, chat) => terminals().some((t) => t.address === address && t.state === "live" && t.labels?.["t4-chat.chat"] === chat);

/**
 * How the pane stands with its host: never reached one yet (`new`), starting the one at `address` since `at`, linked to
 * it, lost it (`dropped`), or done: it ended, or failed with `error`.
 * @typedef {{ phase: "new" } | { phase: "starting", address: string, at: number } | { phase: "linked" } | { phase: "dropped" }
 *   | { phase: "ended" } | { phase: "failed", error: string }} Stand
 */

/**
 * The pane's next step, from the chat's registry `entry` and where the pane stands: connect to the host that runs, start
 * one (only before it ever reached one), wait for the one it started, or stop: the host ended, or its start failed. A
 * host runs while its terminal does (one killed outright leaves its port in the registry); a registry with no terminal
 * is a host started outside Herdr, trusted by its port. A pane that doesn't `own` its chat (a sub-agent's) never starts one.
 * @param {{ port?: number, terminal?: string | null } | null} entry @param {Stand} stand
 * @param {{ now: number, hostAt: (address: string) => boolean, own?: boolean }} o
 * @returns {"connect" | "start" | "wait" | "ended" | "failed"}
 */
export function nextStep(entry, stand, { now, hostAt, own = true }) {
  if (entry?.port && (!entry.terminal || hostAt(entry.terminal))) return "connect";
  if (stand.phase === "starting") {
    const age = now - stand.at;
    return age < START_WITHIN && (age < LISTED_WITHIN || hostAt(stand.address)) ? "wait" : "failed";
  }
  return stand.phase === "new" && own ? "start" : "ended";
}
