# Herdr T4

[Herdr T3](https://github.com/JinJieBeWater/herdr-t3) by [JinJieBeWater](https://github.com/JinJieBeWater), a layout for [Herdr App](https://herdr.dev), with GitHub and Linear in the space panel, more for Review, and a simpler sidebar. Its README covers the layout itself; this one covers only what's different here. Its files, mods and keys are named `herdr-t4` and `t4-*`.

![Herdr T4: the Lists sidebar with Spaces over Agents, an agent at work, and a pull request in the space panel's Pull requests page](docs/user/herdr-t4.png)

## New in Herdr T4

- **Pull requests** (`cmd-shift-u`): a panel page with Branch (the pull requests of the branch the tab works on) and Repo (the repository's open ones, searchable), read through your `gh` login. A pull request shows its checks, reviews and merge state, its stack, reviewers, description and comments, each section folding. When it says Ready to merge, GitHub's merge button and its chevron (Create a merge commit, Squash and merge or Rebase and merge) ask for confirmation and merge it. Reply to a review thread, resolve or reopen it, leave a comment, and add, remove or re-request a reviewer. **Review** opens it in Review (Review extra, local spaces); `⋯` opens it in pulls.review, on GitHub or in Linear.
- **Issues** (`cmd-shift-i`): a panel page with Branch (the issue the branch or its pull request names, as `ENG-123`) and Mine (yours, searchable), from Linear with an API key from the Keychain or `LINEAR_API_KEY`. Change an issue's state, reply to a comment and leave one. Without a key it can show the repository's GitHub issues instead, read only.
- **Code and pictures** in pull requests and issues: fenced code coloured for its language, `diff` blocks coloured as GitHub does, a review thread's code coloured for its file's language with its added and removed lines marked, pictures shown in place, and Markdown tables of screenshots laid out as tables.
- **Send to agent** in Review: pick diff lines (click a line number, shift-click another), add a note and press Send to agent (`cmd-enter`). The tab's agent gets the file, the lines and your note pasted into its input, never sent.
- **Review on other machines**: the panel's Review, Pull requests' Review and the Review bar work on a space reached over ssh, through the `jin.review` installed there.
- **Chat**: right-click an agent between turns → **Continue as chat** to use Claude Code, Codex, Pi, Antigravity or omp in a chat on the same conversation, and **Continue as terminal** on the chat to go back. In a chat, right-click for Copy, Quote and Clear session. A tab's `+` menu starts an agent in a new chat. See [Chat](docs/user/guide.md).
- **Android emulator**: in a local space, the `+` menu's **Android emulator** opens a terminal tab that lists, starts headless or attaches an Android Virtual Device, shows its screen in the terminal, and forwards clicks, drags, long presses, ASCII typing and Back/Home/Recents keys. F3 stops the emulator after confirmation; quitting leaves it running so the next Android tab reattaches. Build, install, launch and logcat stay ordinary terminals (`android run`, `adb logcat`). Remote spaces omit the row. Needs Android CLI/SDK to use and Rust's `cargo` to build the host. See [Android emulator](docs/user/android.md).
- **New tab menu**: the tab bar's `+` opens a terminal or any agent installed where the space is (Claude Code, Codex, Pi…), in a chat when it has one; Settings → Agents switches that to the terminal UI. `cmd-t` is still a terminal at once.
- **Usage limits**: the gauge in the sidebar's footer shows what's left of Claude Code's, Codex's and Pi's plan limits — Pi's being OpenCode Go's session, weekly and monthly ones — and when each resets, as T3 Code does.
- **Text size** in the layout's settings: panels, lists, menus, tabs and code views at 12 to 18 px. Terminals keep their own size.
- **Linux keys**: the layout's keys are on `ctrl-alt` instead of `cmd`, which is the desktop's Super key there (`ctrl-alt-b` for the sidebar, `ctrl-alt-p` for Go to…). See [Keys](docs/user/guide.md#keys).
- **20 more themes** in `extras/themes/`: Catppuccin Frappé and Macchiato, Tokyo Night (Night, Storm, Day), Dracula, Nord, Gruvbox, Rosé Pine (main, Moon, Dawn), Solarized, Kanagawa Wave, Everforest, GitHub and One Dark.

## Different from Herdr T3

- **The sidebar is Lists only**: Spaces over Agents. There's no Inbox, so no cards, Settle, Snooze, Mark unread, Inbox search or Filter by space. An agent's menu is Pin or Unpin, Rename, Copy address, Send back and Close pane.
- **Clean up** has Idle shells and Left behind only.
- **The tab bar** always shows the space's tabs; there's no breadcrumb about the agent in view.
- **No Details, no Actions**: the tab bar ends with `+` and the panel toggle. Review's ranges are in Review's toolbar.
- **No Files**: the space panel has no file browser. A file named in a chat opens in your own app for it.
- `cmd-shift-l` (switch sidebar), `cmd-shift-s` (Settle) and `cmd-shift-b` (Details) are not bound.

Everything, in detail: [the guide](docs/user/guide.md) and [the extras](docs/user/extras.md).

## Install

Requires Herdr 0.1.16 or newer. The chat and Android emulator host need Rust's `cargo`, to build them (the Android emulator also needs the Android CLI and an SDK), and the chat needs herdr-core's `hc` for its sub-agents; without them the rest installs and update says why.

Ask your Herdr agent to add `herdr.dev/layouts/CaoKha/herdr-t4`. By hand: copy `layouts/herdr-t4.json`, `layouts/herdr-t4.svg` and every `mods/t4-*` into `~/.config/herdr-app/`, and merge `keys.json` (`keys.linux.json` on Linux) into yours.

## Update

```sh
git clone --depth 1 https://github.com/CaoKha/herdr-t4 && herdr-t4/scripts/update.sh
```

Coming from Herdr T3, the old `layouts/herdr-t3.*`, `mods/t3-*` folders and `layout:herdr-t3` keys stay where they are, so delete them by hand; pins, actions, layout settings and projects under the old `t3.*` keys start from their defaults. The keys the layout no longer binds stay in your `keys.json`, listed as kept, so you can delete them. See [Update](docs/user/guide.md#update).

## What it runs

What Herdr T3's mods run is listed in its README. Herdr T4 adds:

- `t4-pulls`, while Pull requests shows: `git rev-parse` and `git config --get-regexp` (with `--no-optional-locks`) in the folder the tab works in, on its machine, for the branch and the GitHub remote, and `git for-each-ref --merged` there for the pull requests a branch with none stacks on; `gh api graphql` on this computer, with your `gh` login, to read pull requests and, when you send them, to reply to, resolve or reopen a review thread; `gh api repos/<repo>/issues/<n>/comments` to leave a comment; `gh api repos/<repo>/pulls/<n>/merge` (`PUT`, with `merge_method` and the head `sha`) to merge, squash or rebase it. It downloads the pictures in a pull request's description and comments with `curl` (HTTPS, at most 5 MB each, PNG, JPEG, GIF, WebP or SVG) from the signed addresses GitHub gives your login, into `cache/t4-pulls/`, and deletes them when it stops. **Review**: `git fetch --no-tags` of the pull request's head and base branch into that repository (objects and `FETCH_HEAD` only, no branch or ref changed). **Open in pulls.review**: `jin.review -d owner/repo#N`. Open on GitHub, Open in Linear (`linear.review/owner/repo/pull/N`, which Linear redirects to its review) and a check's link: `open`.
- `t4-issues`, while Issues shows: `git rev-parse` and `git config --get-regexp` in the folder the tab works in, on its machine, for the branch, its `herdr-issue` binding and the GitHub remote; the branch's pull request through `gh api graphql`, when `gh` can read it. The Linear key, once a run: `security find-generic-password -s linear-api-key -w` (macOS), `printenv LINEAR_API_KEY`, then your login shell (`$SHELL -lic`) printing `$LINEAR_API_KEY`; the key stays in memory and goes only to `api.linear.app` in a request header. Linear's API for reading issues and, when you do it, changing an issue's state or commenting. Without a key, GitHub issues through `gh api graphql` on this computer. Pictures as Pull requests', into `cache/t4-issues/`.
- `t4-chrome`, when you open Usage limits: Claude Code's sign-in, from `security find-generic-password -s "Claude Code-credentials" -w` (macOS) or `~/.claude/.credentials.json` (`$CLAUDE_CONFIG_DIR`), Codex's, from `~/.codex/auth.json` (`$CODEX_HOME`), and Pi's OpenCode Go key, from `~/.pi/agent/auth.json` (`$PI_CODING_AGENT_DIR`), each read with `sh -c cat`. Each token stays in memory for that one request, in its header, to `api.anthropic.com/api/oauth/usage`, `chatgpt.com/backend-api/wham/usage` and `opencode.ai/inference/go/v1/usage`; it is never written, logged or passed as an argument, and an expired one is never renewed here.
- The Review extra, on another machine: it reads the `jin.review` daemon's `~/.pulls.review/daemon.pid` with `sh`, writes its session into a private (0600) headers file there, calls it with `curl` on that machine's loopback, and starts it with `systemd-run --user --unit=jin-review` (after `systemctl --user stop jin-review`) so it outlives the command; without a systemd user session, plain `jin.review -d`.

- **The chat** (`t4-chat`, its host built by update under `data/herdr-t4/chat-host/`): each chat's host, a terminal with no pane, runs the agent's own program (`claude`, `codex`, `pi`, `agy`, `omp` or `devin`) on the conversation and talks to the chat over a local socket. **Continue as chat** reads `ps` and the agent's session files to find the conversation a terminal UI has open, and a chat on Claude Code's conversation reads its transcript to show it. Update writes, outside Herdr: `hc` templates in `~/.config/herdr-core/templates/`; `update.sh --without-chat` takes them out.
- `t4-android-host` (built by update under `data/herdr-t4/android-host/`, opened by the `+` menu's **Android emulator** row via `t4-tabs.android:<space>`): resolves `android` and `adb` from `PATH`, else the login shell (`android info sdk` gives the SDK's `platform-tools/adb`), and runs `android emulator list`, `android emulator start --headless <avd>`, `android emulator stop`, `adb devices -l`, `adb -s <serial> shell getprop ro.boot.qemu.avd_name` (falling back to `ro.kernel.qemu.avd_name` or `emu avd name`), `adb -s <serial> shell getprop sys.boot_completed`, `adb -s <serial> exec-out screencap -p`, and `adb -s <serial> shell input tap|swipe|text|keyevent` on this computer. Frames stay in memory and are drawn with the terminal's Kitty graphics; typed text is printable ASCII. The host opens no network sockets and saves no state; the Android CLI it runs may collect usage data under its own settings. Start/stop launcher logs are temporary files in the system temp folder, removed after each command. Update builds the host per source checksum with `cargo --locked`; old Android builds are removed once no running process command line names them.

The layout sends no telemetry.

## Credits and license

Herdr T4 continues [Herdr T3](https://github.com/JinJieBeWater/herdr-t3) by [JinJieBeWater](https://github.com/JinJieBeWater) (Apache-2.0), who built the layout, its mods and extras.

Pull requests' stacks, its conversation and its way of reading and writing GitHub through `gh` are adapted from Branch PR in [munza/herdr-mods](https://github.com/munza/herdr-mods) (Apache-2.0, Copyright 2026 Tawsif Aqib).

The chat (`packages/chat-host/` and `t4-chat`) is rewritten from [herdr-chat](https://github.com/ChmaraX/herdr-chat) by [Adam Chmara](https://github.com/ChmaraX) (MIT License, see `packages/chat-host/LICENSE-herdr-chat`), which this layout vendored before; its Codex test recordings are herdr-chat's.

`t4-chrome`, `t4-spaces`, `t4-agents`, `t4-tabs`, `t4-pane`, `t4-new-menu`, `t4-picker` and the layout start from Herdr App's shipped `workspace-chrome`, `spaces`, `agents`, `tabs`, `pane`, `new-menu`, `picker` and `main`. The Catppuccin themes use the [Catppuccin](https://github.com/catppuccin/catppuccin) palette (MIT License, Copyright (c) 2021 Catppuccin); the T3 Code themes take [T3 Code](https://github.com/pingdotgg/t3code)'s default colors (MIT License, Copyright (c) 2026 T3 Tools Inc.). Icons are [Lucide](https://lucide.dev)'s (ISC License, Copyright (c) Lucide Contributors). The file trees in Files and Review and the panel labels use original [T3 Code](https://github.com/pingdotgg/t3code) (MIT) and [Pierre](https://github.com/pierrecomputer/trees) (Apache-2.0) icon shapes, colored by the active theme. Review counts characters' widths with [get-east-asian-width](https://github.com/sindresorhus/get-east-asian-width)'s table (MIT License, Copyright (c) Sindre Sorhus). Apache-2.0, as Herdr App.
