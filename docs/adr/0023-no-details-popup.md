# No Details popup, and no Actions in the layout

Supersedes [0019](0019-details-popup.md).

Details was a popup under a square-menu button at the tab bar's top right (`cmd-shift-b`): the machine and folder, Open in, the global Actions and a Review row. Everything but Actions was a second door to a surface that already had one: Open in is in Files' header, and Review's ranges and Commits are in Review's own toolbar. The machine row only named the computer. Keeping the popup cost a source watch, its own menu chain and keyboard walk, an anchor computed from the panel's measured width, and a preference record for which rows show. That is a lot of machinery for a second door.

We remove Details and its button, so the tab bar's top-right group is `+` then the panel toggle. Actions were reachable in this layout only through Details, so this layout has no Actions now. `t3-actions` keeps them for its standalone bar (`herdr-t3-actions`, for Herdr's own layout), and the list a person saved stays in shared state.

Bringing Actions back means a control of their own in the tab row: the bar's `▶ | ⌄` is that control, and the `actions` block with no `details` prop draws it.
