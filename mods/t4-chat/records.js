// The chat as its host describes it (packages/chat-host/src/host/protocol.rs `Out`): the copy this pane draws, changed in place
// by each record. The host is the one owner; nothing here decides what the chat holds.

/** A chat no host has described yet. */
export function emptyChat() {
  return { agent: null, items: [], queue: [], state: null, status: { phase: "starting" }, handoff: null };
}

/** Applies the host's record `r` to `chat`. A record for an item the chat doesn't hold changes nothing. */
export function apply(chat, r) {
  switch (r.t) {
    case "welcome":
      Object.assign(chat, emptyChat(), { agent: r.agent });
      break;
    case "snapshot":
      Object.assign(chat, { items: r.items, queue: r.queue, state: r.state, status: r.status });
      break;
    case "put": {
      const at = chat.items.findIndex((x) => x.id === r.item.id);
      if (at < 0) chat.items.push(r.item);
      else chat.items[at] = r.item;
      break;
    }
    case "append": {
      // Only a text grows: every other item comes whole.
      const item = chat.items.find((x) => x.id === r.id);
      if (item?.kind === "text") item.text += r.text;
      break;
    }
    case "remove":
      chat.items = chat.items.filter((x) => x.id !== r.id);
      break;
    case "clear":
      chat.items = [];
      break;
    case "queue":
      chat.queue = r.queue;
      break;
    case "state":
      chat.state = r.state;
      break;
    case "status":
      chat.status = r.status;
      break;
    case "handoff":
      chat.handoff = r.argv;
      break;
  }
}
