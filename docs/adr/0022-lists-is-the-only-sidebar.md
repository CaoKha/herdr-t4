# The sidebar is Lists only

The sidebar used to switch between two bodies: the Inbox, organized by attention (cards for what needs the person, shelves for Working, Snoozed and Settled), and Lists, organized by space (Spaces over Agents). Each brought its own rules: Settle, Snooze and Mark unread existed only with the Inbox, the tab bar became a breadcrumb about the agent in view only with the Inbox, and menus, keys, Clean up and Home all asked which one was selected. We use only Lists, so the second mode was cost with no reader.

Now there is one sidebar, Lists: the `lists` column sits directly in the `sidebar` column, between the brand bar and the footer, with no stack to switch. The Inbox mod and everything only it gave are removed: Settle, Snooze, Woke, Mark unread, the breadcrumb tab bar, its space menu, the sidebar switch and its key, `cmd-shift-s`, the Sidebar shows and After putting away settings, Clean up's Settled block and the `inbox: true` mod-pane declaration.

## Consequences

- Nothing asks which sidebar shows: the tab bar always shows the space's tabs with their status marks, the agent menu is the same everywhere, and `cmd-]` walks the Agents list's rows.
- The `settled` and `snoozed` terminal labels are no longer read or written; labels an older version left on live terminals are ignored.
- Closing a tab, agent or not, goes back to the tab last shown in its space; Home is reached by `cmd-shift-h` or the brand bar's logo, and when the last space goes.
- An installed `mods/t3-inbox` is left alone by `scripts/update.sh`, as no layout names it; the retired keys stay in the person's `keys.json`, listed by the updater as theirs to delete.
