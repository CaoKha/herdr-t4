// What an adapter tells the host about its agent, whatever the agent's own protocol. The host turns these into the
// timeline (timeline.ts); nothing past it sees an agent's own messages.

export type Choice = { id: string; label: string; kind: "allow" | "allow_always" | "deny" };
export type Question = { id: string; text: string; header: string | null; options: { label: string; description: string | null }[]; multiple: boolean; other: boolean };
export type Ask =
  | { kind: "permission"; tool: string; title: string; choices: Choice[] }
  | { kind: "question"; questions: Question[] }
  // An agent extension's own dialog (Pi's select, confirm, input and editor): confirm is a choose of Yes and No.
  | { kind: "choose"; title: string; message: string | null; options: string[] }
  | { kind: "input"; title: string; message: string | null; prefill: string; multiline: boolean };

export type Usage = { contextTokens: number | null; contextWindow: number | null; cost: number | null };
export type AgentState = {
  session: string | null;
  title: string | null;
  model: string | null;
  models: { id: string; name: string }[];
  mode: string | null;
  modes: { id: string; label: string }[];
  usage: Usage | null;
};

export type Queued = { id: string; text: string };

export type AgentEvent =
  // A message the agent took, the chat's or another sender's (`hc send`): `from` names that sender. The agent is working.
  | { t: "user"; id: string; text: string; from?: string }
  // The agent began working on its own (an extension's follow-up), with no message to show.
  | { t: "start" }
  // Messages sent while it works, waiting for their turn: the whole list each time.
  | { t: "queue"; pending: Queued[] }
  // `delta` adds to what streamed; `text` replaces it (an agent's final copy). `parent`: the tool whose sub-agent said it.
  | ({ t: "text"; id: string; parent?: string; thinking?: boolean } & ({ delta: string } | { text: string }))
  // Sent again with the same id as more of the call is known (its input streams in).
  | { t: "tool"; id: string; parent?: string; name: string; title: string; paths: string[]; input: unknown }
  | { t: "tool_result"; id: string; ok: boolean; output: string; edited: string[] }
  | { t: "ask"; id: string; ask: Ask }
  // Answered here or elsewhere, withdrawn, or timed out in the agent.
  | { t: "ask_closed"; id: string }
  // A notice with a `key` replaces the last one with that key (a retry's attempts), and `text: null` takes it away.
  | { t: "notice"; level: "info" | "warning" | "error"; text: string; key?: string }
  | { t: "notice"; key: string; text: null }
  | { t: "state"; state: Partial<AgentState> }
  // Another session: what was shown belongs to the last one.
  | { t: "reset" }
  | { t: "done"; why: "end" | "stopped" }
  | { t: "done"; why: "error"; error: string }
  | { t: "exit"; code: number | null; why?: string };

// What only the host adds: where it saved a tool's whole output, when it's long.
export type HostEvent = AgentEvent | { t: "output_file"; id: string; file: string };
