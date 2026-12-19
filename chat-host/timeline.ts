// What the chat shows, and the only place it changes: each event goes through applyEvent. An item that doesn't change keeps
// its object, so what to send the mod is what changed by reference.
import type { AgentState, Ask, HostEvent, Queued } from "./events.ts";

// A tool's output in its card: its last lines. The rest is in the host's file, opened in a terminal.
export const SHOWN_LINES = 20;

type Level = "info" | "warning" | "error";
// Ids are the agent's, unique within a kind only: an ask may share its tool's id.
export type Item =
  | { kind: "user"; id: string; text: string; from: string | null }
  | { kind: "text"; id: string; parent: string | null; text: string; thinking: boolean }
  | {
      kind: "tool"; id: string; parent: string | null; name: string; title: string; paths: string[]; input: unknown;
      status: "running" | "ok" | "failed" | "stopped"; output: string; lines: number; file: string | null; edited: string[];
    }
  | { kind: "ask"; id: string; ask: Ask }
  | { kind: "notice"; id: string; level: Level; text: string };

export type Timeline = {
  items: Item[];
  queue: Queued[];
  state: AgentState;
  busy: boolean;
  exited: { code: number | null; why: string | null } | null;
  nextNotice: number;
};

export const emptyTimeline = (): Timeline => ({
  items: [], queue: [], busy: false, exited: null, nextNotice: 1,
  state: { session: null, title: null, model: null, models: [], mode: null, modes: [], usage: null },
});

type ItemOf<K extends Item["kind"]> = Extract<Item, { kind: K }>;
const find = <K extends Item["kind"]>(tl: Timeline, kind: K, id: string): [number, ItemOf<K> | undefined] => {
  const is = (it: Item): it is ItemOf<K> => it.kind === kind && it.id === id;
  return [tl.items.findIndex(is), tl.items.find(is)];
};
const put = (tl: Timeline, at: number, it: Item): Timeline => ({ ...tl, items: at < 0 ? [...tl.items, it] : tl.items.with(at, it) });

// The work ended: nothing stays running and no question waits.
const settle = (items: Item[]): Item[] =>
  items.filter((it) => it.kind !== "ask").map((it) => (it.kind === "tool" && it.status === "running" ? { ...it, status: "stopped" } : it));

const notice = (tl: Timeline, level: Level, text: string, key?: string): Timeline => {
  const [at] = key ? find(tl, "notice", key) : [-1];
  const id = key ?? `notice-${tl.nextNotice}`;
  return { ...put(tl, at, { kind: "notice", id, level, text }), nextNotice: key ? tl.nextNotice : tl.nextNotice + 1 };
};

export function applyEvent({ timeline: tl, event: e }: { timeline: Timeline; event: HostEvent }): Timeline {
  switch (e.t) {
    case "user": {
      const working = { ...tl, busy: true, exited: null, queue: tl.queue.filter((q) => q.id !== e.id) };
      return find(tl, "user", e.id)[1] ? working : put(working, -1, { kind: "user", id: e.id, text: e.text, from: e.from ?? null });
    }
    case "start":
      return { ...tl, busy: true, exited: null };
    case "queue":
      return { ...tl, queue: e.pending };
    case "text": {
      const [at, was] = find(tl, "text", e.id);
      const text = "text" in e ? e.text : (was?.text ?? "") + e.delta;
      return put(tl, at, { kind: "text", id: e.id, parent: was?.parent ?? e.parent ?? null, thinking: was?.thinking ?? Boolean(e.thinking), text });
    }
    case "tool": {
      const [at, was] = find(tl, "tool", e.id);
      const call = { name: e.name, title: e.title, paths: e.paths, input: e.input, parent: e.parent ?? was?.parent ?? null };
      // Not working (a history replayed, a late call after a stop): nothing shows as running.
      return put(tl, at, was ? { ...was, ...call } : { kind: "tool", id: e.id, ...call, status: tl.busy ? "running" : "stopped", output: "", lines: 0, file: null, edited: [] });
    }
    case "tool_result": {
      const [at, was] = find(tl, "tool", e.id);
      const text = e.output.replace(/(\r?\n)+$/, ""), lines = text ? text.split(/\r?\n/) : [];
      const base = was ?? { kind: "tool" as const, id: e.id, parent: null, name: "", title: "", paths: [], input: null, file: null };
      return put(tl, at, { ...base, status: e.ok ? "ok" : "failed", output: lines.slice(-SHOWN_LINES).join("\n"), lines: lines.length, edited: e.edited });
    }
    case "output_file": {
      const [at, was] = find(tl, "tool", e.id);
      return was ? put(tl, at, { ...was, file: e.file }) : tl;
    }
    case "ask":
      return find(tl, "ask", e.id)[1] ? tl : put(tl, -1, { kind: "ask", id: e.id, ask: e.ask });
    case "ask_closed":
      return { ...tl, items: tl.items.filter((it) => !(it.kind === "ask" && it.id === e.id)) };
    case "notice":
      if (e.text === null) return { ...tl, items: tl.items.filter((it) => !(it.kind === "notice" && it.id === e.key)) };
      return notice(tl, e.level, e.text, e.key);
    case "state":
      return { ...tl, state: { ...tl.state, ...e.state } };
    case "reset":
      return { ...tl, items: [], queue: [], busy: false, exited: null, state: { ...tl.state, session: null, title: null, usage: null } };
    case "done": {
      const ended = { ...tl, busy: false, items: settle(tl.items) };
      if (e.why === "error") return notice(ended, "error", e.error);
      // A second report of the same stop says nothing more.
      return e.why === "stopped" && tl.busy ? notice(ended, "info", "Stopped.") : ended;
    }
    case "exit":
      return { ...tl, busy: false, queue: [], items: settle(tl.items), exited: { code: e.code, why: e.why ?? null } };
    default:
      return e satisfies never;
  }
}
