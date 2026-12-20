// The pane's link to its chat's host: a WebSocket to 127.0.0.1 (packages/chat-host/src/host/server.rs). Herdr closes a mod's
// WebSocket at 8 unread messages, so the host sends at most 4 before an ACK, and the pane ACKs each message as it reads it.
//
// A mod reload leaves the old build's objects to QuickJS's cycle collector, which can take hours, and its tasks never
// run again: a link it left open would hold the host's window shut. So each build closes the links older builds left.
import { WebSocket } from "websocket";

const ACK = JSON.stringify({ t: "ack" });
const LINKS = Symbol.for("t4-chat.links");
const BUILDS = Symbol.for("t4-chat.builds");
const BUILD = (globalThis[BUILDS] = (globalThis[BUILDS] ?? 0) + 1);

/** Connects to the host the registry `entry` names: `next()` gives each message's records, null once it closes. */
export async function connect(entry) {
  /** @type {Set<{ build: number, close: () => void }>} */
  const links = (globalThis[LINKS] ??= new Set());
  for (const old of links) if (old.build < BUILD) old.close();
  const ws = await WebSocket.connect(`ws://127.0.0.1:${entry.port}/`);
  let closed = false;
  const link = {
    build: BUILD,
    send: (record) => ws.write(JSON.stringify(record)),
    async next() {
      if (closed) return null;
      let message;
      try {
        message = await ws.read();
      } catch {
        link.close();
        return null;
      }
      // A lost ACK is a slot the host never gets back: start over on a new link instead.
      ws.write(ACK).catch(() => link.close());
      // The host sends text messages only.
      return String(message).split("\n").map((line) => JSON.parse(line));
    },
    close() {
      if (closed) return;
      closed = true;
      links.delete(link);
      ws.close().catch(() => {});
    },
  };
  links.add(link);
  await ws.write(JSON.stringify({ t: "hello", token: entry.token }));
  return link;
}
