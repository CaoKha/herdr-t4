# Lists: Spaces and Agents

Geometry, constants and edge rules of Lists (`t3-spaces`, `t3-agents`). The [RECIPE](../../../RECIPE.md) says what Lists shows and how it behaves; shared sizes are in [t3-tokens](../t3-tokens.md); hover details and space marks are in [sidebar](sidebar.md).

## Headings

Spaces and Agents share the column equally, each at least 90px. Each heading is 32px, with touching 28px buttons (16px icons).

## Spaces

- The list starts 4px below its heading. Rows are 32px, 1 apart (T3 puts 8 between folders; see t3-tokens "Deliberate differences"), padding 8, gap 10: a 16px space mark and the medium name.
- With more than one machine, group by machine; an empty machine gets a `New space here` row. The machine heading's right-click offers New space here and Connect when the machine is connected or its core was rebuilt; a sleeping machine has no menu.
- Connect keeps its machine-specific accessibility label; no tooltip repeats the row's machine name. A rebuilt machine's Connect runs `hc machine rm`, then `hc machine add`.
- When `hc machine ls --json` reports `keeps_running_after_logout === false`, the machine heading keeps its connection dot and adds a `blocked` circle-alert after it: a 20px micro row button with a 12px icon, using `trigger()` and its tooltip/focus handling. Its label says agents stop when you disconnect and offers the fix. Clicking opens the shipped `machine-add` dialog (width 560), never runs `sudo`, and never folds the heading. The modal covers the button, so the trigger keeps no popup-open stamp. True or a missing field shows nothing; the report needs remote herdr-core 0.1.21+. The next machine refresh removes the warning after repair.
- Git facts only when unusual: `repo · branch ↑2 ↓1`, leaving out `main` and `master`. Reads are read-only `git status` and `git rev-parse` with `--no-optional-locks -c core.fsmonitor=false`, without untracked scans, on place, command, turn or reconnection changes, with a slow foreground fallback. Machines come from `hc machine ls --json`.
- A local repository's pending folder watch is cancelled as soon as no space uses it, and every watch is released when the view closes. A late event or read cannot restart a released watch. Git probes still have a 60-second foreground fallback; remote repositories use no local watch.
- Worktrees nest under their repository with tree lines. Fold state is kept per repository.
- With the checkout closed, two or more worktrees sit under a dim synthetic checkout at the first worktree's old position; a single one stays a plain `repo · branch` row. Clicking the synthetic checkout opens it once with `space.new`, replacing the row without moving the group; a bare repository folds instead.
- The viewed worktree stays outside a fold and out of its hidden count.

### Space dragging

- Drag 6px to reorder within the space's machine. A checkout moves with its expanded worktrees; a worktree moves only among its siblings.
- The lifted row is `selected` with a shadow, with an insertion gap. Release commits with `space.move`, holding the intent until the model echoes it. Esc or leaving cancels.
- The gap names a side of a group (or a sibling), not a model index. A checkout opening at a synthetic row keeps that gap meaningful; a vanished or no longer legal boundary cancels the drop. Release counts current folded members and Home, not synthetic rows.
- Drops wait for pending automatic moves to echo or time out before translating the gap into a host index. Both types of move use the same current order; once settled, number and previous/next space keys follow the full row order, including folded worktrees but not Home.

## Agents

- Rows 36px, radius 6, 1 apart, padding 8, gap 10, a 16px program slot.
- The viewed and attention-needing agents stand out; others recede until hovered, working ones at 70%.
- Before the status, time in state (`<1m`, `5m`, `3h`, `2d`, 12px). Hover cross-fades it to a pin control over 150ms.
- No inline machine mark: the hover details card carries it.
- With no space header above the row (sorted by priority, or pinned), the space's name follows the agent's, dim 12px, only where it fits whole; short of room it isn't drawn and the name takes the width.

### Sorting and groups

- Sort by space or by priority. Pinned is a shared group in either sort.
- Priority headers: 32px, 2px further out than the rows, padding 8, a dim 12px label, a normal-weight count and a 12px chevron. Space headers use T3's project-folder form: 8 above, a 16px mark, the medium name, and a right-click space menu.
- A closed group shows its hidden count and urgency mark, and keeps the viewed row outside the fold.
- Each draw or one-second tick observes the current agents, terminals and pins (`observe`): it updates history and drops fold choices and pins for ended agents on machines it has heard from. Shown or hidden, it then groups, and the same group member order feeds both `setAgentOrder` and `t3-agents.rows`.
- Next and Previous include members of closed groups. A sub-agent without a top-level row is represented by its listed ancestor. If focus reports a terminal but no agent, use that terminal to find its ancestor.
- The sort menu hangs right-aligned 4px below its button, fades in over 150ms, 28px rows; the same button closes it.
- Sorting and folding animate over 150ms ease-out: moved rows slide from their old place, new ones fade in from 40px above, departing ones fade where they are; group headers take part. No animation while dragging, or for more than 40 simultaneous changes. Fold chevrons cross-fade their direction. Pressed rows use `selected`.

### Sub-agents

- A parent's fold chevron comes before the time. Folded by default, with a dim hidden count in a badge 20 high and at least 20 wide.
- A first-level sub-agent's row is 28 in, each level below 20 further. Status marks sit in a 20px column on every row.
- Tree lines are 1.5 wide and run down the parent icon's centre, 15.25 from the row's edge (a level down, 35.25). A middle child's line runs on; a last child's turns in: 9.75 long, 6 radius, ending 4 before the child's icon. Worktrees under a checkout use the same lines, their icon 20 in, level with a sub-agent's.
- Blocked or errored sub-agents still show one step in while folded.
- A sub-agent with its own pane appears once, under its parent, unless pinned.
- When the row standing for the agent in view changes (its own row, else its sub-agent row, else the lit ancestor), the next frame scrolls it just into view, only while Lists shows in the active window. A row under the pointer isn't scrolled to, and a wheel turn cancels a pending reveal. Windowed, the list moves its top; shorter, its scroll box scrolls to the row.
- A folded sub-agent in view lights its parent. Reading a viewed done agent changes its mark to Idle but keeps it in Done until left.
- Fold state of ended agents is dropped.

### Clicks and pins

- A top-level row runs `agent.focus`; a sub-agent row peeks (`terminal.peek`).
- Pins are one hand-made order (`shared/pins.js`), shared with the agent menu and the tab bar; a new pin goes to the top of Pinned. Unpin offers Undo ([sidebar](sidebar.md#undo-notice)), which restores just the pin in its place.
- The pin is a 16px button holding a 12px icon. Hover or keyboard focus changes it to `pin-off`; click or Enter unpins without opening the agent.
