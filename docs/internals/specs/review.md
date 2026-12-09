# Review

The optional Review page (`extras/mods/review`, for the pulls.review fork): toolbar, range and base menus, group tabs, tree, diff text and refresh. The [RECIPE](../../../RECIPE.md) says what Review does; decisions are ADRs [0013](../../adr/0013-space-panel-pages-share-one-frame.md), [0014](../../adr/0014-review-groups-filter-the-tree.md) and [0017](../../adr/0017-space-panel-surfaces.md); which repository it reads is in [space-panel](space-panel.md#which-repository-review-reads); the tree row is Files' ([files](files.md#tree-rows)). Shared sizes are in [t3-tokens](../t3-tokens.md).

## Toolbar

- T3 `DiffPanel`'s head, but 32 high, not T3's inline 28 with 12 below (`h-7 mb-3`; 40 is its sheet mode), as [Files' file header](files.md#file-header) (`check-pane.cjs` holds it to the layout). Its menus (scope, fold, settings, status, the comparison target's) hang 4 under their buttons from `controls.js` `HEADER` / `BELOW`, never a fixed offset. 12 horizontal (R1), no rule below (T3's subheaders in the panel). The scope button leading it keeps a `sm` button's own 10 padding both sides: its box at 12, under the panel head's first tab's box, its words at 22, where Files' first crumb's are (`check-pane.cjs`).
- Buttons are all `sm` (28) with 14px icons (T3's diff toolbar) and the `chrome` hover and on (t3-tokens "Buttons"): range, commit `‹ ›`, Analyze, fold menu, settings, navigation toggle. Icon buttons are 4 apart (P3), the commit `‹ ›` too; text buttons and icon groups are 8 apart. The comparison target (a combobox trigger) stays `xs`, as T3.
- Popovers open 4 below their button (top 38), right-aligned to it. Page popovers write `review.<name>Closed` when an outside press closes them (see [storage](../storage.md)).
- No repository: the toolbar says `Review` and navigation is disabled. A range with no changes says `No changes`.

## Range menu

- Changes, Uncommitted, Outgoing, Incoming, each with its count as `3 commits` / `1 file`; zero disables a row unless it is the one shown. Opened by keys, the first row is lit; by the pointer, none.
- A separator, then the searchable Commits submenu (list at most 320).
- Branch ranges show `head → base`, `vs base` under 640px; a commit shows its short SHA with `‹ ›`.
- `review.scope[:commits]` opens it by command.
- Counts, commits and refs are read afresh on every opening, outside render; a late read applies only if its token, root, space and base haven't changed.
- It draws at once, never a "Reading…" note: the last read of the same repository root and base (`review-scope.js`, kept for the mod's run, [storage](../storage.md)), its numbers replaced as the fresh read lands. With nothing read for that root and base: the rows' names, their counts' places blank and not greyed; past 150ms still reading, `…` there. ↑/↓, Home, End and typeahead work throughout.
- A range picked before the fresh read lands waits for it, then goes only if that row is still pickable in the fresh read (a count, or the range shown); otherwise nothing happens and the menu stays with the fresh counts. Commits opens at once, on the last read's commits until the fresh ones land.

## Comparison target

- Changes has a separate target button, 36–192 wide, opening a 288 wide searchable popover: BRANCH and REMOTE sections, 28px rows, list at most 256. Automatic is left out while searching.
- Local branches except head, each paired with its same-name remotes (origin first) and a 22×14 remote switch; then at most 200 newest remote-only branches, excluding HEAD. Default branch first, then newest.
- Choosing a base opens `base...head` without analysing. The switch leaves the menu open.
- The chosen base is kept per space (`review.bases`); Changes counts and Commits follow it. `review.base` opens it by command.

## Group tabs

- With two or more groups: one horizontal, scrolling, non-wrapping row under the toolbar, across diff and tree, on the toolbar's edge, with no rule below. Rule-based groups count as well as AI groups.
- Row: 12 horizontal (the toolbar's edge), 8 vertical, 6 apart. Tabs radius 8, no outline, padding 8/2. Line 1: 14px category icon, 12px medium name, critical mark. Line 2 (11px): additions/deletions, file count, and a 14px progress ring once reviewed. Binary-only groups get no meaningless line-count separator.
- Current group on the `chrome` on fill, others the hover fill, as the panel's tabs.
- Clicking a group starts it at the top in diff and tree.
- An AI group's summary heads the diff: 13px medium title over 12px `muted` text, at most 160 high, with no rule under it. Rule-based boilerplate is left out.

## Tree

- The navigation column works as Files' ([files](files.md#layout)), with this page's own open state and width and the same narrow breakpoint: under 640 wide (`NAV_NARROW`), picking a file in the tree, by click or key, folds the column for this run (`narrowNav`), and its toggle shows or folds it without touching the kept open state. Until a pick, and from 640 up, the kept state governs.

- Only the current group's folders and files, then its subgroups as rows: category, name, critical, count, reviewed. Subgroups start open, folders folded. A subgroup is never compacted into its sole folder. Clicking a subgroup opens it and scrolls to its header.
- Files keep Files' natural order; diff, line requests and `j`/`k` follow it.
- One current file: from a click, `j`/`k`, or the file at the diff viewport's top. Jumps expand ancestors.
- Reviewed boxes precede icons; folder and subgroup boxes are tri-state; removed files keep an empty slot. Reviewed files dim and strike through.
- Files and folders can drag into terminals using their absolute paths under the Review repository and the space's machine; compact folders use their outermost real path, never `group:<key>/` prefixes. Deleted files (`missing` or Git `removed`) and subgroup rows cannot drag.
- Files' shared native tree menu ([files](files.md#tree-menu)): Open, Reveal, Open with, relative Copy path and Insert into the tab's last active terminal; remote paths omit local apps. Deleted files offer only Copy path; subgroup rows have no menu. Right-click preserves the current file, folder folds and reviewed state; its row stays highlighted while the menu is open. `cmd-w` closes menus before the Review tab. Real dragging and right-clicks require user verification.
- Folder rows read a per-folder file index built with the tree, not a filter of the whole group per row.

## Diff

- R1 throughout: file headers 12 horizontal, the reviewed box on the left and the last 20 slot on the right; hunk rows 12 horizontal, text truncated 12 inside the right; file comments 12 horizontal; line-comment cards 12 outside; group summary 12 horizontal.
- Only code and hunk headers use the window's code font; everything else the layout font.
- Code is coloured by syntax kind from the theme: keywords `ansi5`, strings `ansi2`, functions `ansi4`, types, properties and attributes `ansi3`, numbers and tags `ansi1`, constants `ansi6`, comments `dim`; variables, punctuation, operators and whatever the daemon leaves unkinded (Markdown prose) `foreground`. Every one of them, and the `+`/`-` signs, is mixed 32% into `background` (`review-load.js` `dimmed`), past Catppuccin's 22% step from `foreground` to `muted`, so code sits below `muted`.
- Wrapped rows are 20 high. Unicode wide characters, combining marks and joined sequences keep their shapes and break safely.
- Settings' Lines: Wrap/Scroll is this page's own, independent of Files.
- A binary file shows only its `binary` header and requests no rows.
- The diff and the group summary over it are on `background`, as T3's diff on `--code-background` (nav-column.js puts the content there); the toolbar, group tabs and the navigation column stay on the panel's `chrome`. File headers sit on the diff's ground, the stuck one too (the file in front isn't lit; the tree says which). A 1px `border` rule across the diff under the row before each file and group header shows where a file ends and the next starts: none before the first, nor between a group header and its first file. It is never on a header itself, so a header at the view's top or stuck there has none (`rows.js` `ruleUnder`). Nothing else in it is ruled or outlined, as Pierre's diff: hunk rows on `foreground` 5% (Pierre's separator), a line's note card on 4% with radius 8 (a critical one on `blocked` 10%), and split's sides are 1px apart on the panel's `chrome`.
- Added and removed lines are washed in `ansi2` / `ansi1` at 5.5% (`0e`); picked lines in `accent` at 15% (`26`) in place of it, their numbers in `foreground`.
- Sticky file headers stay opaque over scrolling code. Translucent theme checkbox colours keep their own alpha when scaled.

## Send to agent

- A press on a line's number (either column, unified or split) picks it; shift-press moves the far end within the same file, a shift-press in another file does nothing. A left press elsewhere in the diff, except the right 16 (the scrollbar's strip), or Escape lets go; so do changing the range and the review going. No keyboard extension: the diff has no focused line. The list's rows hold no handlers (Herdr refuses one registered in a virtual list's item renderer): the diff's own left and right presses find the line from the list's scroll offset and its items' heights, and its numbers by their column.
- While lines are picked, a bar is pinned 12 above the diff's foot, 12 in from each side, 40 high, popover style (radius 8, `popover`, `border`, shadow): count and file name, a one-line note, then `xs` primary **Send to agent**. Without an agent it shows why and the button is off. `cmd-enter`, Enter in the note, and the `lines` menu row (right-press on a line; outside the pick it picks that line first) send too; the menu runs `review.send`.
- Target: the tab's last active terminal when its program is an agent, else the tab's first agent terminal. A plain program is refused, not just a missing terminal: `terminal.paste` is unbracketed when the program hasn't asked for bracketed paste, and every newline would run.
- Text (`lines.js`): per side a `path:start-end (old|new)` line (one line: `path:n`) over a fence named by the extension (`Makefile` → `makefile`, none → bare), at least one backtick longer than any run in the code; no `+`/`-`; a trailing CR dropped; a number gap starts another block. Added and context are the new file's; removed and context the old file's (a rename's old path). A pick with both is two blocks, old then new, each a contiguous run of its file, rather than one `diff` block whose numbers would fit neither file. Then the note. A leading space, no trailing newline, as Insert. Other control characters refuse the send.
- Delivery is `menus.js` `paste`, Insert's: clipboard, `pane.focus`, `terminal.paste`, the old clipboard back after 150 ms, one paste at a time, a non-text clipboard left alone. Once pasted, the pick and note clear. A pick whose ends a refresh removed says so and clears.

## Refresh and memory

- While visible in the active window and space, refresh every 15s. A page with no review read yet does its first read while it shows in the active space, even with the window behind another; every later read waits for the window. Page, row, base-commit and whole-file reads check the live view before sending and before applying the result, even before the visibility timer sees a hide. Hidden replies do not change the diff, folds, or errors. Pending refreshes merge into one catch-up page read on return.
- After that page read, resume any pending whole-file opens for the same files and revisions. A rerun need not wait for the old reply. Independent whole-file opens do not supersede each other or a page or row read. Closing the Review tab, evicting the space's data, or changing scope discards unfinished opens; closing and re-adding starts at the default range. In Herdr's own layout there is no tab instance; hiding its Review page still defers reads.
- A running analysis still reports progress and completion while Review is hidden. Its completion or start acknowledgement defers the page refresh until Review returns.
- Full data, rows and layout caches only for the last three shown spaces; eviction releases them and late reads can't refill them. Analysis status stays light, per space.
- The layout has no Review bar by default (one can be added as the RECIPE says), and nothing analyses on opening a surface: pick a range and Analyze on the page.

## Settings

Language, Agent and Model are settings submenus (Model searchable); a pick closes only that submenu. `review.settings[:language|agent|model]` opens them by command.

## Standalone Review bar

- A count or `mod.open:pulls-review` keeps the space and working directory it was invoked for. The logo's menu opens only if that source is still current after Git returns, and its rows inherit that source. Switching spaces cannot carry an old selection into the new space, even if both show the same working directory.
- In Herdr mode the count may request analysis; a commit or branch picked from the menu never does. The menu closes after the panel handoff, not before it. PWA, browser and official CLI modes still open outside Herdr with the selected repository and range, for a local folder only; on a remote space they say so. A remote repository is read every 10 s: `watchFolder` sees this machine only.

## Programs

`jin.review` and the shared read-only Git range/base/ref helpers, run on the space's machine (`on`); Review's `config.json`.

## Remote transport

A remote space's Review talks to the daemon on that space's machine (`daemon.js`, one connection per machine):

- State: `sh -c` there reads `~/.pulls.review/daemon.pid`, writes the session's `Cookie`, `Origin` and `Content-Type` lines to `~/.pulls.review/herdr-headers` (umask 077, the shell's own `printf`), and prints the port and that file's path. The session never reaches an argv.
- Calls: `curl -sS -X <method> -H @<headers file> [--data-raw <json>] -w "\n%{http_code}" http://127.0.0.1:<port><path>` there, its last line the status. A curl that fails (exit ≠ 0) is a failed fetch; the same one retry, and one more on 401, as the local path.
- Start, when none answers: herdr-core kills everything a remote command started once it returns, `setsid` and the daemon's own fork included; a systemd user unit survives. With `systemctl --user` there: `systemctl --user stop jin-review` (a dead daemon's unit stays active under RemainAfterExit), then `systemd-run --user --collect --unit=jin-review -p Type=oneshot -p RemainAfterExit=yes --working-directory=<root> jin.review -d --no-open --worktree`. Without one: plain `jin.review -d --no-open --worktree`, and a daemon gone right after says Review can't keep it running there. No `jin.review` there says how to install it.
- Another worktree on a running daemon needs nothing: every review route registers the path it is given (the daemon's `reviewTree`).
