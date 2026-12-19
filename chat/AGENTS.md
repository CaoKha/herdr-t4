# The chat

[herdr-chat](https://github.com/ChmaraX/herdr-chat) (MIT), vendored at `1b1fa66` and changed here. The root
`AGENTS.md` applies; this adds what is the chat's own.

- `host/`: one Node process per chat (TypeScript run through Node's type stripping: no enums, no parameter
  properties, `.ts` in imports). `host/providers/<agent>/` is one adapter per agent, behind `host/providers/types.ts`.
- `herdr-app/mods/`: `chat` (the chat view) and `new-chat` (the launcher and the `new-chat.*` commands).
- `docs/dev/architecture.md` first; a wire-protocol change changes the host, the mod and `docs/dev/protocol.md` together.
- The ids stay herdr-chat's (`herdr-chat.*` terminal labels, `data/herdr-chat`, `herdr-chat-lock.ts`): chats started
  before keep working, and an upstream fix still applies.
- Upstream's installer (`install/`, `install.sh`) and its own copies of Herdr's mods are left out. Read them at
  upstream `1b1fa66` when changing how herdr-t4 installs the chat.
- Verify with `npm run typecheck` and `npm test` here; `scripts/check.sh` runs both.
