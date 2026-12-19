# Menus

Context menus (`t4-menu`, opened through `shared/menu.js`), submenus (`shared/submenu.js`) and the keyboard rules every popup list follows. The [RECIPE](../../../RECIPE.md) has the table of what each object's menu offers; panel, row and position tokens are in [t4-tokens](../t4-tokens.md) "Components" and "Menu rows".

## Context menus

- **Coverage**: every row or item in the sidebar and tab bar that stands for an object (agent, space, checkout, machine, tab, pane) opens that object's menu on right-click. Plain buttons (`+`, sidebar toggles, the brand bar, Home entries) and lists inside popups don't.
- **One object, one menu**: wherever it is right-clicked, the menu is the same, computed by `t4-menu` from the target's current state; callers pass only which object.
- **Opening**: at the pointer, 220 wide, at most 260 high. The press stops bubbling; it doesn't select, switch or take the keyboard; it dismisses the hover details card and clears hover highlights.
- **Groups**, in this order, separated by rules, empty groups not drawn: destination (Continue on, Continue as chat, New tab, Open, New space here, Split, Zoom pane or Unzoom pane); state (Pin or Unpin); names and copies (Rename or Rename tab, Copy address, Copy path, Send back, Send right-clicks); worktrees (New worktree, Open worktree); ending (Close, Close pane, Remove worktree last).
- **Wording**: verbs only; the object is what was right-clicked. The agent and pane menus say `Close pane`, to tell it apart from the tab's Close. Toggles name the state after acting: Pin / Unpin. Only items that open another dialog end in `…`.
- **Unavailable items are left out**, not greyed as T3 does: a shorter menu costs less attention ([ADR 0001](../../adr/0001-trade-off-order.md)).
- **Selection follows the displayed command and target**: click, Enter and delayed submenu opening keep their selected item when live rows move. If that item is no longer available, the pending selection does nothing. A menu left with no rows (its tab or space closed) closes its chain on the next tick, never in render.
- **Icons**: the same icon as the button doing the same thing elsewhere (Agents' pin and pin-off), every one `t4-menu/icons/`' own at the layout's 1.75 stroke, none borrowed from Herdr's `workspace-chrome` (drawn at 2; `check.sh` fails a borrowed one, `check-menu.cjs` reads each row's). Split right is `panel-right`, Split down `panel-bottom`.
- **Right column**: only a command's key, written as tooltips and New write keys (`tip.js` `keyLabel`: `⌘D`, `⇧⌘D`), never the raw binding. Nothing else goes there. New tab runs `t4-tabs.new:<space>`, as every way of opening a tab does ([tab-bar](tab-bar.md#new-tabs)), and shows `t4-tabs.new`'s key only on the space in view, where the key acts.
- **Danger**: only `Remove worktree`, which deletes, uses `ansi1` text; never a filled block. `Close` already confirms when a program runs, so it stays plain, as T3's Archive.

### Item conditions
- Continue on <machine>: a top-level agent whose `app` is `claude-code`, neither working nor blocked; one row per machine from `machines()` with `layout: "ready"` other than its space's ("this computer" for `null`); in its pane's menu too, so it's reachable with the sidebar hidden. Runs `t4-tabs.continue:<address>:<machine>`. The agent stops before its work is packed and starts again where it was if landing fails, so one copy is ever live; the stash keeps the source checkout clean for the branch to come back. Never on a chat's agent.
- Continue as chat: with the chat installed (a floating `new-chat` block in the layout, which takes the command), an agent with no parent, neither working nor blocked, in a space on this computer, whose `app` or program key is Claude Code's, Codex's, Pi's, Antigravity's or omp's; in its pane's menu too. Runs `new-chat.continue:<address>`: the chat finds the session (none yet: a fresh chat), stops the terminal UI and puts the chat in its pane's place, or refuses with a toast.
- Continue as terminal: instead of the items above, on a chat's host terminal (`t4-chat.chat` or `herdr-chat.chat` label) with no parent, neither working nor blocked, on this computer, whose chat is in a pane; in that pane's menu too. Runs `t4-chat.to-terminal:<chat>` (or herdr-chat's `chat.to-terminal:<chat>`): every copy gets it and the chat's own pane acts. A t4-chat's is in `specs/chat.md`; its agent comes from its pane's published record (`withChats`), not `agents()`. Not gated on the `new-chat` block. A chat mod older than this command ignores it.

- Pin / Unpin: top-level agents only; `t4-tabs.pin:<address>` / `t4-tabs.unpin:<address>`, Unpin offering Undo.
- Rename / Rename tab: top-level agents only (no live agent ancestor along the parent chain, aligned with `shared/name.js`), hidden while Pi's `pi.session` names the agent. Shows `Rename` when it is the tab's only top-level agent and `Rename tab` when another top-level agent shares the tab; both run `tab.rename` on its tab.
- Send back: a sub-agent split out on its own whose parent still lives.
- Close pane, on an agent: the terminal address has a live pane, including a sub-agent before its first status report. Runs `t4-tabs.close-pane`, which confirms and leaves first as × does.
- Copy address: terminals and pane headers; a click copies the address (such as `t2`), which the row doesn't show; never mod panes.
- Machine heading: New space here and Connect, only when connected or its core was rebuilt.

### Not done

- Agents group headers: they only fold.
- The tab bar's empty space, Home, the brand bar, footer buttons, lists inside popups.
- A Copy submenu (T3's Path / Branch / Thread ID), multi-select menus.

## Submenus

T3's `MenuSub`. Used by Files' Open with and Review's Commits and settings.

- **Hover intent**: resting 100ms on a trigger row opens its submenu; with one open, moving to another row also waits 100ms before switching.
- **Safe triangle**: from the pointer where it left the trigger row to the submenu's near top and bottom corners. Moving inside it neither switches nor closes; the pointer gets 300ms to cross an intervening row.
- **Placement**: [t4-tokens R4](../t4-tokens.md): `subPlace(row bounds, width, …, viewport width)` puts the submenu against the trigger row's right edge with its first row level with it; if only the left fits, it flips left; if neither fits, it takes the roomier side, narrowed to it. It never covers the trigger row. Herdr clamps an overlay that leaves the window instead of flipping it, so the flip and the narrowing are computed.
- **Keyboard**: → or Enter on the trigger opens it with the first item lit (or its search field focused); ← or Esc closes only the submenu, back to the trigger, and the parent takes the keyboard back as the submenu closes (`popup-menu.js` `menuClosed`; Herdr refuses `focus()` while a view draws, so never in render); a pick closes the whole chain.
- **Carriers**: in Files each level is its own native `openOverlay` popup, placed under or beside its row, as Herdr's `win98` menus do. Which menu hangs under which is kept in this run's `globalThis.t4Popups` ([storage](../storage.md)), so closing a parent closes its children. A transparent canvas holding several levels is ruled out: its empty parts still block input. The Review page draws its menus inside the pane: `subPlace` works within the panel's width, and the parent's outside-press handler lets presses in its submenu through.
- The trigger row keeps its highlight while its submenu is open (`menuRow`'s `open`).

## Popup lists and keys

- Arrows wrap and scroll the highlight into view, except a row held by the pointer (the wheel follows the pointer).
- Menus without a search: opened by keys (Enter or Space on their button, →, a shortcut), the first row is lit; opened by the pointer, nothing is, and an immediate Enter does nothing until navigation or hover ([t4-tokens "Menu rows"](../t4-tokens.md)). Leaving a row clears it.
- Home and End jump in menus without a search; in a search field they stay caret keys.
- Typeahead lasts 750ms; repeating a letter cycles through items starting with it.
- Pressing the opening button again closes the popup rather than reopening it (`trigger()`, t4-tokens P6).
- Searchable New, Go to and the filter follow their own first-match rules.
- With a popup or dialog owning the keyboard, all four tab and pane close keys close the overlay instead. Popups keep their own close-key contexts, `t4-pane` and `t4-chrome` included; otherwise a close key can destroy the tab behind an overlay.
