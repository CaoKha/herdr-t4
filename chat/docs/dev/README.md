# Developer docs

For working on herdr-chat. The setup and the tests are in
[CONTRIBUTING.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/CONTRIBUTING.md).

- [architecture.md](architecture.md): the host, the mods, the hidden host
  pane, sub-agent chats, the install.
- [protocol.md](protocol.md): the wire contract between the host and its
  clients (the mod, `herdr-chat-host inspect`, the tests). Both sides change
  together.
- [providers.md](providers.md): one chat UI for several agents; the adapter
  seam and what each agent supports.
- [visual-v2.md](visual-v2.md): the chat's look and feel. The mod's code
  cites its sections (`visual-v2.md §3`).
- [debugging.md](debugging.md): debugging what is drawn (layout, scroll, jumps):
  the debug dump, driving the app, drawing the model on screen, measuring
  frames of a screen recording, and the UI-zoom trap.

Older notes (the research) call the chat mod `pi` or `pi-chat`, its names before `chat`, and the project pi-chat before herdr-chat.

## Research

The investigations behind designs that aren't obvious from the code:

- [research/pi-gui-chat.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/pi-gui-chat.md): can Herdr show an
  agent as a native chat, and why a host process in a herdr-core terminal.
  [research/pi-gui-chat-problems.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/pi-gui-chat-problems.md): the
  risks of that design, and how Orca, T3 Code and Paseo handle each. Their
  sources, with `path:line` citations: [research/sources/](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/sources/).
- [research/split-glitch.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/split-glitch.md): keeping the chat in
  Herdr's agents list without a visible host pane (the hidden pane).
- [research/subagent-chat.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/subagent-chat.md): sub-agents as
  chats, opened from the agents list.
- [research/provider-claude.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/provider-claude.md) and
  [research/provider-codex.md](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/provider-codex.md): driving Claude
  Code and Codex as long-lived structured agents. Their recorded runs are in
  [research/samples/](https://github.com/ChmaraX/herdr-chat/blob/1b1fa66/docs/dev/research/samples/); upstream's `tests/fixtures/codex/build.mjs`
  built the replay fixtures from them.
