# Chat

The new chat's pane (`mods/t4-chat`): its rows and its composer, after T3 Code's chat (`apps/web/src/components/chat/`). T3 draws with blur, scale and shimmer the host can't draw or the layout won't run (AGENTS.md, Behaviour): solid surfaces stand in for glass, and running work is a still row. Shared sizes are in [t4-tokens](../t4-tokens.md).

## Column

- Rows and composer share one column, at most 736 wide, centred, 16 in; 16 above the first row.
- Space between rows is each row's own bottom padding: 16 under the person's message, 8 under the agent's text, a thought, an ask or a notice, 2 under a tool row.

## Rows

- The person's message: a bubble at the column's end, at most 80% wide, radius 16, padding 12, `foreground` at 5%; Markdown at 14. A message another agent sent says `From <name>` over it, 11 `dim` at 70%.
- The agent's text: no bubble, Markdown at 14, 4 × 2 padding. A sub-agent's text and tool rows are 28 further in.
- A thought, a tool call: one row, 24 high, radius 6, its icon (16) in a 24 slot, 6 apart, the label `dim` and truncated, a 12 chevron at 70% when it opens. A thought's label is its first line without Markdown's marks; `Thinking` while it is the last row of a busy agent. A tool's label is its call's title, else its name; the icon is the terminal for a shell command, a pen for an edit, an eye for a read or a search, else a wrench. Failed: the icon `ansi1` and a 12 `x` at the end; stopped: `Stopped`.
- A click opens it, 28 in: a thought's Markdown (at most 384, then it scrolls); a tool's output in 13 mono (at most 256), under `… n earlier lines` when the host kept only the last.
- A permission ask: the tool's icon, the call's title in 12 mono (20 a line, at most 160); 30 in under it, 12: a `shield` and `Waiting for approval` in `blocked`, then the choices as words, `·` apart, the allowing ones (Allow, Always allow) in `foreground` medium, Deny `dim`, underlined on hover.
- A notice: an error or warning is a row with `circle-alert` in `ansi1` or `blocked` and its text at 80%; an info notice is a centred 12 `muted` line between two 1-high rules.
- `Working…` (`muted`, 24 high) is the last row while the agent works.
- Following: new records scroll to the end only when the view was at its end or the person just sent. It scrolls to a 0-high mark after the last row, as a plain scroll area reveals a row taller than the view by its top. A new host (a new token) numbers its items from 1 again, so what was opened or picked under the old one is dropped; a reconnect to the same host keeps it.

## In the layout

The host has no pane ([ADR 0024](../../adr/0024-a-chat-host-has-no-pane.md)); the chat pane speaks for its agent (`place.js`), and `shared/chat.js` shows the pane as that agent wherever the layout shows panes and agents.

- The pane looks for itself in the layout document every 500 ms for 10 tries, then every 5 s, until the document has it, and again if its pane leaves `panes()`; while it has it, it publishes every 500 ms. Its tab opens unnamed, so the chat's title names it.
- Its word: `blocked` while an ask is open or after its agent exited non-zero (a failed turn needs the person, as `tree.js` `ownStatus` reads `error`); `working` while busy; `idle`; none while starting, waiting for a terminal UI, ended, failed or exited cleanly. A run that ends (from working or blocked) while its tab isn't the focused one in the active window is `done` until the person looks; a dropped link keeps the last word, so a run that ends while it reconnects counts. `since` changes with the word, not with a look.
- Its title is the agent's session title, else the agent's name; its icon is its agent's.
- The Agents list, tab bar, picker and pane header take a chat whose host runs and has a word as an agent of the host's address on its chat pane. Clicking its row or the keys that walk agents focus the chat pane; closing its pane or tab asks first, as for any running program, and the confirmed close kills its host at once; its row has no Pin yet, in its menu or on hover. A space it is in counts as at work for Clean up, and a terminal its agent starts is its sub-agent.
- The commands block looks every 5 s, as a backstop for closes the layout didn't make (Herdr's own space close, a tab's menu): a live host on this computer whose chat has had no pane in the document for 10 s is killed. An unreadable document ends nothing; an app that quits leaves its panes in the document, so its hosts live on; another machine's hosts are its own commands block's.
- A sub-agent chat is a host another agent started with `hc run` (the `claude-chat` and `pi-chat` templates run `t4-chat-host run`): a new chat in the folder it runs in, which labels its own terminal `t4-chat.role=subagent` and `t4-chat.agent`. It is its parent's: the sweep never ends it, and closing a pane or tab that shows it neither asks nor kills it. Its agent menu offers Open as chat (`t4-chat.open:<address>`, a new tab of a space on this computer) while it runs here and no pane shows it; its row under its parent then goes to that pane. The pane only reaches the host its parent started: once that ends, it says so, with no Start again.

## Hand-offs

The chat shows no file, diff or long output itself; it sends them where the layout shows them (`handoff.js`).

- A link in the agent's text or the person's message: `http(s)` in the browser; a path, `file:///…` or `file://localhost/…`, from the chat's folder when relative, in Files (`t4-tabs.open-file:<space>:<absolute path>`, the space in view), without the line it may name; `%20` is decoded and `~/` is the home folder. Anything else (another scheme, `file://server/…`, `//server/…`) opens nothing and says so in a toast. Files opens a path inside its root and says when one is outside it.
- An open tool row lists the files its call names, each opening in Files.
- A turn that changed files ends in a row naming them (a successful call that edits; a turn ends at the next message, or once the agent is done), each opening in Files, and Review, which opens the space's Review without putting it away when it already shows (`t4-tabs.open-review`).
- Files and Review follow the space's folder, not the chat's: a chat working in another folder gets "Not in Files" for its files, and Review shows the space's repository. Review is an extra; without it, Review says so in a toast.
- Continue as terminal (`t4-chat.to-terminal:<chat>`, the agent's menu): the header says `Opening the terminal UI…`, without Start again, and the chat takes no message while the host stops its agent, names its terminal UI's command (its session, else a fresh one) and ends; there is no time limit, as the host answers or ends. The command starts in a split right of the chat, first waiting for the host's pid to end, so two programs never write one session; once its pane shows (within 5 s) it is focused and the chat's pane closes. A host that ends without answering, or a pane that doesn't show, is said in a toast and the chat stays, its Start again continuing the conversation.
- A tool's row shows the last 20 lines of its output. While its host runs, `… n earlier lines · Show all in a terminal` opens the whole output (the host's `chats/<id>.out/<item>.txt`, `docs/internals/storage.md`) in `less` in a terminal split below the chat; once the host ends the file is gone, and the line is plain.

## Composer

- What's queued sits over the composer, 12 apart, each a dashed bubble (radius 16, 8 × 12, `muted` text and a 40% `muted` border) at the column's end with an `xs` ghost `x`, Remove from the queue.
- An open question or choice is a panel on the composer's top edge, 22 in each side, top corners 16, `popover` with a `border`: its header (`dim`, truncated), `n/m` when there are several questions, a Dismiss `x`; its text in Markdown (14, `foreground` at 85%); its options 6 below, each a row (padding 6, radius 6, 10 apart) with a 16 radio, or a box where several can be picked, its label 14 medium and its description 11 `dim`. A choice goes at a click; a question goes on with Next question, then Submit answer(s), with Previous after the first. A question that takes "other" has its own field under its options (Enter there goes on), so a message being written in the box stays apart; typed text takes the pick's place where one goes (its radio no longer marked), as T3's, and joins the picks where several do. Next waits until the question has a pick or typed text: the host refuses an answer without one.
- The message box: radius 16, `raised` with a `border` and the `xs` shadow; the text 16 in, 16 above and 8 below, 14, two lines tall at first, growing to nine. An input ask is answered there, its title under the text with a Dismiss `x`; meanwhile send reads Answer.
- Its footer, 8 in: the model and mode pickers (`shared/inline-menu.js`, opening upward; a check on the one in use), the context used (`42%`, one decimal under 10; its tooltip the tokens, `84k/200k`), then send: a 32 circle in `solid` with a 14 `arrow-up`, greyed (`foreground` at 12%) with nothing typed, and with Stop, while no host is linked; while the agent works and nothing is typed it is Stop, a 8 `solid_foreground` square.
- Enter sends, Alt-Enter steers into the run, Escape stops. While a model or mode menu is open the root's key context is `T4ChatMenu`, whose ↑ ↓ Home End Enter Escape drive the menu even from the message box: the box's own keys would win over the root's `on_key_down`.
