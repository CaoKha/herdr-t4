# Herdr T4

A layout for the Herdr App that lets you keep many agents open at once and look only at the few that need you.

## From Herdr

**Space**:
A Project opened on one machine, holding some tabs.
_Avoid_: workspace; don't call a Space a project

**Project** (a T3 Code concept):
A record of one folder on one machine. It outlives its Space; New can reopen it on the same machine and folder.
_Avoid_: bookmark

**Agent**:
A terminal program that reports its state (working, blocked, done, idle) to Herdr.
_Avoid_: thread (T3 Code's name), session

**Sub-agent**:
An agent started by another agent, listed under its parent.
_Avoid_: child, worker

**Top-level agent**:
An agent that is not a sub-agent.

**Program**:
A terminal program that doesn't report a state, such as lazygit or vite.
_Avoid_: tool, app

**Chat**:
An agent drawn as a conversation in a `t4-chat` pane, run by its host (`t4-chat-host`), a terminal with no pane.
_Avoid_: chat mode, chat view

**Machine**:
A computer managed by `hc machine`: this one, or a remote one reached over ssh.
_Avoid_: host, server

## Sidebar

**Lists**:
The sidebar, organized by Space, made of two lists: Spaces and Agents.
_Avoid_: list mode

**Pinned**:
The group of pinned agents at the top of the Agents list, kept in the order you arranged.

## State

**Viewed agent**:
The agent in the focused pane.
_Avoid_: current agent, selected agent

**Unread done**:
An agent that is done but you haven't looked at yet, shown as a dot.

## Places and entry points

**Home**:
A quiet place to go (`cmd-shift-h`, the brand bar's logo): a hidden space that belongs to no Project and holds just one thing (a mod or a shell), never an agent.
_Avoid_: dashboard, start page

**Settings** (layout settings):
The layout's own settings page, separate from Herdr's Settings; it only holds preferences that differ from person to person (see ADR 0009).
_Avoid_: preferences, config, T4 settings

**Go to**:
The jump panel opened by `cmd-p`, one row per pane.
_Avoid_: picker (the mod's name), search

**Clean up**:
The clean-up dialog opened by the trash icon in the sidebar footer and by `cmd-shift-r`: empty shells waiting at their prompt outside the current tab (**Idle shells**) sit in a folded block, closed by row or all at once; each program still running in a space with no top-level agent any more (**Left behind**) is a card you can jump to or stop on its own; programs in a space with an agent count as in use and stay out.
_Avoid_: Close idle, Clear, Running, Background (old names); recycle bin, Trash (closed terminals can't be restored)

**Action**:
A saved command that the standalone `t4-actions` bar's `▶` runs in a new tab or split. The herdr-t4 layout has no Actions.
_Avoid_: task, script

**Review**:
A space's content awaiting review, and the single closable Review tab that shows it; switching away keeps it, closing releases it.
_Avoid_: diff, changes, review pane

**Space panel**:
The single panel on the right of the window, made of at most one tab for each page the layout has: Pull requests, Issues and, with the extra, Review. Its content follows the space across terminal tabs; open state, maximize, tab list and current item are kept per space, the width once for the whole window. Hiding keeps it, closing releases it.
_Avoid_: side panel, panel bar

**Navigation column**:
The column to the right of the content in a space panel tab: a column header plus a list or the file tree. Each page keeps its own width and open state.
_Avoid_: aside, sidebar, file bar

**Files**:
The read-only file tree and preview, a space panel page the layout doesn't place; where one does, each file gets a tab, and the generic Files tab shows the full-width tree.
_Avoid_: file browser, file explorer
