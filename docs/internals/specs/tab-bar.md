# Tab bar

Geometry, constants and edge rules of the 40px tab row (`t4-tabs`, plus the `tabs-end` and `window-end` blocks), tab navigation and close safety. The [RECIPE](../../../RECIPE.md) says what the bar shows; shared sizes are in [t4-tokens](../t4-tokens.md).

## Tabs

- 24px, radius 6, 12px text; the active tab and a hovered one take the `chrome` on and hover fills (t4-tokens "Buttons").
- `shared/tab.js`, shared with the panel head's tabs. All the space's tabs: a 16px leading slot with the 12px program or terminal icon, the name, a trailing 16px state slot (kept empty without a state, so the width doesn't follow it). Hover or keyboard focus turns the leading slot into the close button (12px `×`, radius 4, `tab` surface), over the icon as T3's; the state stays at the end. The `×` is a keyboard stop only while it shows.
- At least 96px for short names (t4-tokens "Deliberate differences").
- Full names until crowded. Then the longest shrink first, the active tab to 240px and the others to 144px; then the strip scrolls.
- On active-tab or room changes only, bring the active tab into view with the least movement. Wheel scrolling is left alone.

## New tabs

- Every way the layout offers to start a new tab runs `t4-tabs.new`, never `tab.new` itself: `cmd-t`, Home's button, and, as `t4-tabs.new:<space>`, New's pick, Terminal in the `+` menu and New tab in the tab and space menus; an agent from the `+` menu goes as `t4-tabs.new-agent:<space>:<name>` (each part URI-encoded) and starts the same way with the agent's own command. Android emulator, in the `+` menu's Terminal group for a local space, goes as `t4-tabs.android:<space>` and opens a terminal tab named Android at the space's current folder running the installed Android host (or warns when the host is not built); remote spaces omit the row and warn if asked, and at Home, with no space open, or for a missing space it opens New instead. A local space whose folder is gone warns instead.
- While a close's landing hasn't shown yet (`going`), the neighbour Herdr picked isn't recorded as a visit in `trail` (space → last shown tab, in memory only; each frame drops tabs that are gone, and a restart loses it).

## Hidden sidebar

- The row starts at `toggleLeft` (`shared/sidebar.js`), the brand bar's own inset, so the sidebar toggle stays on the same screen points shown or hidden ([sidebar](sidebar.md#brand-bar)). Outside macOS's window buttons that is 8.
- Then the toggle, `Show sidebar`: a 28 ghost `sm` icon button, nothing else. It says nothing of the agents (no counts or marks): their state is the sidebar's, and Herdr's own notice says when one needs the person. It carries 4 on its right, so what follows is a group's 8 away (t4-tokens P3).
- That 8 is the brand bar's from the same toggle to Herdr's tile ([sidebar](sidebar.md#brand-bar), `BRAND_GAP`): the sidebar has one gap between icons.
- Nothing else before the tabs: no brand, as T3's collapsed sidebar leaves only its trigger (Home is `cmd-shift-h`, or the brand bar once shown), at Home or away: no counts, no blocked agents. `check-hidden-row.cjs` holds it.

## Home row

- `home-row`, t4-tabs part `home`: the row over a whole Home (`work-home`, [home](home.md#look)), always 40, a window drag. Its ground is Home's `background`.
- When Home's tab is one `asciicn-wallpaper` pane and `t4.homeShown` names this Home ([storage](../storage.md)), it draws the same picture at the same size and `right`, `top + 40`, at its opacity, cut to the row, so row and Home read as one picture. Otherwise no picture: never another Home's or a mod's no longer there.
- Sidebar shown: nothing of its own but window buttons. Hidden: `toggleLeft`, the toggle alone, then the Undo notice on a `chrome` pill (28 high, 8 in, radius 8), as it has a ground over the picture.
- Window buttons of the layout's own (Windows, Linux) at the right end, drawn as `window-end`'s, and as there none while the space panel is open: its head has them (unverified: the demo runs on macOS). `check-home-row.cjs` holds it.

## Tab tooltips

- Only a clipped name gets a label: `tip.js`'s tooltip, below the tab, with the whole name (t4-tokens P5). Whole names get none, and the state isn't said: `×` leaves the mark in view. Any press on the tab hides it; it stays down while a drag is held.
- The close button's tooltip, `Close tab`, waits 500ms; only the active tab's shows the key.

## Zoom group

- When Herdr's native zoom is on in a multi-pane tab, the tab becomes a 24px dashed-outline group, radius 6, one icon-and-name segment per pane. The zoomed segment is lit as the active tab (`foreground` 7%), at most 240px; others at most 144px.
- The tab's state stays at the group's end. The group has no close, tab menu or drag (shortcut in code).
- Clicking a segment focuses that pane and moves the zoom, without restructuring splits. Splits come back with the pane's zoom button or `cmd-shift-enter`; the bar has no button for it.

## Top-right group

Shaped as T3 `chat/PanelLayoutControls.tsx`: 28×28 ghost `sm` buttons, 16px `plus` and `panel-right`, 4 apart (t4-tokens P3, T3's `gap-1`).

- `+` is a trigger (t4-tokens P6) opening `t4-menu`'s `new-tab` popup under it, 220 wide, end-aligned: Terminal and, in a local space, Android emulator, a rule, then the agents Herdr's `knownAgents` reports installed on the space's machine. What each machine last answered is kept for the run (`known-agents.js`, the JS context the mods share) so the popup opens at its height; t4-tabs asks this machine at start and the menu asks again on each open. Before any answer it says it's checking. Its key stays `t4-tabs.new`, a terminal at once.
- Order: `+` (`tabs-end`), then the closed panel's `panel-right` (`window-end`, the `window` part of `t4-tabs`). The panel toggle holds the corner while the panel is closed, `+` while it's open; Home has neither. The 4 between them is `window-end`'s, drawn while the toggle shows (`panel.js` `windowEndPx` counts it), so the corner button ends 12 from the edge either way. Windows/Linux window buttons come last, 8 apart from the group.
- The group's right edge comes from the layout's `tabs-end-inset` (12, owned by no mod), aligned with the pane header's last control (t4-tokens R1). On a Mac with the panel closed, the toggle is 12 from the window edge and `+` 44; with the panel open, `+` is 12 from the work column's edge, and the panel and window buttons move to the panel head, onto the same screen points: the panel head's padding puts its last button 12 from the window edge too (`check-buttons.cjs` and t4-chrome's `check-surfaces.cjs` hold both at 12).
- The two blocks size themselves with `layout.resize`; leftovers under half a pixel after zoom aren't rounded up, or adjacent blocks gain a 1px gap.
- That resize follows a frame's measure, so it lands a frame late. Whatever shows or hides the panel (`panel.js` `showPanel`) resizes `window-end` in the same go to what it will draw (`windowEndPx`), so the frame that shows the change already has the toggle where it ends up. `check-buttons.cjs` holds `windowEndPx` to the drawn width; `check-panel.cjs` checks every open and close sizes it.
- On the 40px bar they take the `chrome` surface's fills (t4-tokens "Buttons"), as the brand bar and panel head do. Tooltips sit below.

## Tab interactions

- Click selects, double-click renames, right-click opens the tab menu, middle-click closes (the same `t4-tabs.close-tab:<id>` as `×`, so a running program asks first). Drag starts at 6px; Esc or leaving the bar cancels; keyboard focus is held only while dragging. Wheel only scrolls; it never switches tabs.

## Navigation keys

- Agent next/previous (`cmd-]` / `cmd-[`) walks the Agents list's rows (`t4-agents.rows`) without wrapping, folded groups included, not pane-less sub-agents. From Home, next takes the first row and previous the last.
- Tab next/previous wraps through the displayed tabs; `cmd-1…9` numbering follows them too.
- The floating keys block can advance navigation with no strip present. The strip and the tab-number / tab-cycle commands advance from the current Herdr observation before using the same tab order, regardless of which block drew first. Repeating an unchanged observation does not repeat a zoom or record a temporary close neighbour as a visit.
- Space keys follow sidebar order, folded worktrees included, skipping Home and synthetic checkout rows; space numbers stay stable.
- When the layout knows the destination, prepare its work frame before selecting it (`fitRow`):

  | Where | `work-view` | `work-main` | `tabs-row` |
  | --- | --- | --- | --- |
  | Home, one mod's pane | `work-home` | `home-main` (unseen) | as for a framed Home (unseen) |
  | Home, Terminal or split | `work-away` | `home-main` (no pane header) | 8; 40 with a hidden sidebar or window buttons |
  | Elsewhere | `work-away` | `main` | 40 |

   Herdr closes the mods in the branch not shown and starts them again when it shows: at a whole Home the bar's other parts (`tabs`, `tabs-end`, `window-end`, `bar-measure`) and the pane bar are closed, so their commands answer "need the mod loaded" there, and leaving Home starts them with their measures empty. `bar-measure`'s `close()` writes `compact` false; a Review bar, its reader, reads it again once `bar-measure` has measured.

   Spaces clicks and keys, Go to, agent jumps and new tabs in an existing space share this arrival step. The first frame with the destination's content uses that frame and its [saved panel](space-panel.md#column). Hiding or showing the sidebar is the same step: `t4-tabs.toggle-sidebar` (`cmd-b` and both sidebar buttons) sends the row's height with `layout.toggle`, since a render after the toggle lands a frame late. Herdr's own `layout.toggle:sidebar` still works, a frame late.

## Close landing

- Closing the shown tab, or its last pane, returns to the space's previous tab, agent or not; with no space left, Home. With panes left, stay in the tab.
- Background closes never navigate. Without history (after restart), Herdr's choice stands.
- Layout closes leave first and close second, so an unread neighbour isn't marked seen.
- External closes and program exits can flash Herdr's choice for a frame. After leaving, the layout gives back a consumed done (writing `herdr.seen`) and retries failed label writes; staying 3s counts as seen. A brief neighbour or done flicker remains possible.

## Close confirmation

- Every layout ×, a tab's middle-click, close key, context-menu Close and Go to's `ctrl-d` asks `hc get <terminal> --json` first. Only the terminal's own shell: close at once. A running program, or no answer: ask.
- `Close terminal "<name>"?` with `This stops the running process and clears its history.` Several programs: a plural title and a list of names. A tab's lone pane uses the tab's name.
- A tab close covers the terminal identities in that tab and whether closing it also closes its space. Check that scope when accepting the answer and again after any wait to land elsewhere. A new terminal or a newly last tab needs a fresh answer, with the space consequence shown if it applies. The same or smaller scope can close on the existing answer.
- Enter confirms, Esc cancels. The space's last pane uses Herdr's own Close space. Direct `tab.close` / `pane.close`, palette included, stay native: the palette lists only Herdr's commands, so it can't reach the layout's close.
- Unlike T3, which asks before closing any terminal (`confirmTerminalClose`) and has a setting to stop asking, a bare shell closes at once and there is no setting: asking about a shell is noise, and turning the question off for running programs isn't a preference worth a switch ([ADR 0009](../../adr/0009-settings-hold-real-preferences.md)).

## t4-tabs commands

The floating `tabs-keys` copy handles these even with the sidebar hidden or the panel maximized; the keyed ones are in the RECIPE's key table.

- `t4-tabs.{panel,review,files,pulls,issues,home,settings,new,next,prev,undo,cleanup,toggle-sidebar}`, `t4-tabs.new:<space>`
- `t4-tabs.close-tab:<id>`, `t4-tabs.close-pane:<id>`, `t4-tabs.cleanup-now:<serial>`
- `t4-tabs.pin:<address>`, `unpin:<address>` (Unpin offers Undo); `repin:<from>:<to>`, the chat's when its agent changes terminal: the pin moves in place, before the old terminal ends and pruning would drop it.
- `t4-tabs.space:<n>`, `space-next`, `space-prev`, `tab:<n>`, `tab-next`, `tab-prev`
- `t4-tabs` (`keys` block) also records live non-Home spaces into `t4.projects` ([storage](../storage.md)) outside `checking()`, and owns Clean up with its `stop-pane:<pane>` and `go-pane:<pane>` ([dialogs](dialogs.md#clean-up)).
