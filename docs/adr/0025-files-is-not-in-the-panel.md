# Files isn't in the space panel

Revises [0017](0017-space-panel-surfaces.md) and [0018](0018-files-follow-t4-surfaces.md): the layout no longer has a `files` slot. The person reads code in their own editor and rarely opened the tab, so it only added a row to `+` and a key.

- What the panel offers, and which kept tabs show, follow the slots in `panel-body`. A layout that adds `files` back gets the page, its menu row and its tabs, with no other change.
- `mods/t4-files` still ships: Review's menus and popups are opened as that mod, and Review shares its tree.
- `t4-tabs.open-file` opens a file in the person's own app where there's no Files, as Herdr does for a path clicked in a terminal.
