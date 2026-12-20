# A chat's host has no pane

The new chat (`mods/t4-chat`) runs its agent in a host terminal (`packages/chat-host/`). herdr-chat, the chat it replaces, gives that terminal a pane in the chat's tab and marks it `hidden` in Herdr's layout document, so Herdr itself counts the chat as an agent: its toasts, `agent.next`, done turning idle when seen. No command reaches a pane's `hidden`, so herdr-chat writes the document itself, timed between the app's own reads; a write that lands at the wrong moment loses a tab the person just opened, and it needs a 0-px fallback when the flag doesn't hold.

We give the host no pane. The chat pane reads the layout document (never writes it) to learn its own pane, then publishes its agent in shared state; `shared/chat.js` shows that pane as the agent in the layout's panes and joins it to `agents()`, as it already did for herdr-chat's chat pane. The chat works out done and idle itself. The commands block ends a host whose chat pane has been gone from the document for a while.

The cost: Herdr's own agent features don't see chats. `agent.next` and `agent.prev` skip them, Herdr sends no toast when a chat finishes, and Herdr's agent list (pins included) doesn't have them. Reopening this means a supported way to hide a pane, or to give a mod pane an agent.
