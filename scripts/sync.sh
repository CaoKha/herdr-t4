#!/bin/sh
# After editing this repo: copy t4-actions and the Review extra to their standalone repos, then update the local Herdr App (update.sh).
# Real copies, not symlinks: Herdr App doesn't load a mod's own SVGs through a symlink.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
actions=${HERDR_T4_ACTIONS:-$src/../herdr-t4-actions}
review=${HERDR_PULLS_REVIEW:-$src/../herdr-pulls-review}
gen="--exclude gpui-kit.d.ts --exclude jsconfig.json"

# shared/ holds one source for what several mods use; a mod can't import outside its folder, so each gets a copy.
share() { f=$1; shift; for d; do cp "$src/shared/$f.js" "$src/$d/"; done; }
share name mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-picker mods/t4-menu
share program mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-picker mods/t4-menu mods/t4-actions
share tree mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-picker mods/t4-actions
share status-mark mods/t4-pane mods/t4-agents mods/t4-tabs mods/t4-picker mods/t4-chrome extras/mods/pulls-review
share project mods/t4-agents mods/t4-picker mods/t4-spaces mods/t4-new-menu mods/t4-tabs mods/t4-actions mods/t4-menu
share projects mods/t4-tabs mods/t4-new-menu
share new-space mods/t4-spaces mods/t4-new-menu
share tip mods/t4-menu mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-picker mods/t4-chrome mods/t4-spaces mods/t4-actions mods/t4-home mods/t4-new-menu mods/t4-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues mods/t4-chat
share details mods/t4-agents mods/t4-tabs extras/mods/pulls-review
share measured-text mods/t4-actions mods/t4-chrome mods/t4-tabs
share tab mods/t4-tabs mods/t4-chrome
share agent-step mods/t4-home mods/t4-tabs
share motion mods/t4-agents mods/t4-spaces mods/t4-actions mods/t4-pulls mods/t4-issues
share focus extras/mods/review mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-chrome mods/t4-spaces mods/t4-actions mods/t4-home mods/t4-new-menu mods/t4-picker mods/t4-files extras/mods/pulls-review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues mods/t4-chat
share list mods/t4-chrome mods/t4-tabs mods/t4-agents mods/t4-pane mods/t4-actions mods/t4-menu mods/t4-new-menu mods/t4-picker mods/t4-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-issues mods/t4-pulls mods/t4-chat
share zoom mods/t4-agents mods/t4-tabs mods/t4-picker
share chat mods/t4-agents mods/t4-tabs mods/t4-picker mods/t4-pane mods/t4-menu
share space-arrival mods/t4-agents mods/t4-tabs mods/t4-picker mods/t4-menu mods/t4-spaces mods/t4-new-menu mods/t4-actions
share sidebar mods/t4-chrome mods/t4-tabs mods/t4-spaces mods/t4-agents
share layout-settings mods/t4-actions mods/t4-agents mods/t4-chrome mods/t4-files mods/t4-home mods/t4-issues mods/t4-menu mods/t4-new-menu mods/t4-pane mods/t4-picker mods/t4-pulls mods/t4-spaces mods/t4-tabs extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-chat
share store mods/t4-agents mods/t4-tabs mods/t4-pane mods/t4-chrome mods/t4-spaces mods/t4-actions mods/t4-home mods/t4-new-menu mods/t4-picker mods/t4-menu mods/t4-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues mods/t4-chat
share pins mods/t4-agents mods/t4-tabs mods/t4-menu
share menu mods/t4-agents mods/t4-spaces mods/t4-tabs mods/t4-pane
share panel mods/t4-chrome mods/t4-tabs mods/t4-files extras/mods/pulls-review extras/mods/review mods/t4-pulls mods/t4-issues
share terminal-context mods/t4-tabs mods/t4-files mods/t4-chrome extras/mods/pulls-review extras/mods/review mods/t4-pulls mods/t4-issues
share surfaces mods/t4-chrome mods/t4-tabs mods/t4-files extras/mods/pulls-review extras/mods/review mods/t4-pulls mods/t4-issues
share scroll-strip mods/t4-tabs mods/t4-chrome
share submenu mods/t4-files extras/mods/review
share git mods/t4-agents mods/t4-picker mods/t4-spaces mods/t4-new-menu mods/t4-tabs mods/t4-actions mods/t4-chrome mods/t4-files mods/t4-menu mods/t4-pulls mods/t4-issues extras/mods/pulls-review extras/mods/review
share review-git extras/mods/pulls-review extras/mods/review
share review-menu extras/mods/review
share review-scope extras/mods/review
share pierre-icons mods/t4-files mods/t4-chrome extras/mods/review
share pierre-icons-data mods/t4-files mods/t4-chrome extras/mods/review
share file-tree mods/t4-files extras/mods/review
share file-listing mods/t4-files extras/mods/review
share menus mods/t4-files extras/mods/review
share nav-column mods/t4-files extras/mods/review mods/t4-pulls mods/t4-issues
share menu-row mods/t4-pane mods/t4-files mods/t4-actions mods/t4-chrome mods/t4-menu mods/t4-tabs extras/mods/review extras/mods/asciicn-wallpaper extras/mods/pulls-review mods/t4-issues mods/t4-pulls mods/t4-chat
share open-in mods/t4-files extras/mods/review
share panel-states mods/t4-files extras/mods/review mods/t4-pulls mods/t4-issues
share color mods/t4-menu mods/t4-actions mods/t4-agents mods/t4-spaces mods/t4-tabs mods/t4-pane mods/t4-chrome mods/t4-files mods/t4-home mods/t4-new-menu mods/t4-picker extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues mods/t4-chat
share button mods/t4-menu mods/t4-actions mods/t4-agents mods/t4-spaces mods/t4-tabs mods/t4-pane mods/t4-chrome mods/t4-files mods/t4-new-menu extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues mods/t4-chat
share trigger mods/t4-actions mods/t4-chrome mods/t4-pane mods/t4-tabs mods/t4-spaces mods/t4-agents mods/t4-files extras/mods/review extras/mods/asciicn-wallpaper extras/mods/pulls-review mods/t4-pulls mods/t4-issues mods/t4-chat
share popup-menu mods/t4-files extras/mods/review
share palette mods/t4-home mods/t4-chrome mods/t4-new-menu mods/t4-picker mods/t4-pulls mods/t4-issues
share images mods/t4-pulls mods/t4-issues
share pictures mods/t4-pulls mods/t4-issues
share code mods/t4-files mods/t4-pulls mods/t4-issues
share github mods/t4-pulls mods/t4-issues
share installed mods/t4-pulls mods/t4-issues extras/mods/review
share inline-menu mods/t4-pulls mods/t4-issues mods/t4-chat
share ago extras/mods/review mods/t4-pulls mods/t4-issues
share shelf mods/t4-actions mods/t4-pulls mods/t4-issues
share segmented mods/t4-pulls mods/t4-issues
share field mods/t4-files mods/t4-pulls mods/t4-issues
share known-agents mods/t4-tabs mods/t4-menu
share paging mods/t4-pulls mods/t4-issues
share page mods/t4-pulls mods/t4-issues
share open-url mods/t4-tabs mods/t4-pulls mods/t4-issues extras/mods/pulls-review extras/mods/review
share composer mods/t4-pulls mods/t4-issues
# The checks' fake elements and loader, beside each mod's checks: a standalone repo has no shared/.
share check-kit mods/t4-actions mods/t4-chrome mods/t4-files mods/t4-new-menu mods/t4-pane mods/t4-picker mods/t4-spaces mods/t4-tabs extras/mods/pulls-review extras/mods/review mods/t4-pulls mods/t4-issues mods/t4-chat
# The file tree's icons (pierre-icons.js's, scripts/vendor-files-icons.ts makes them; a folder's two): each mod draws only its own.
for d in mods/t4-files mods/t4-chrome extras/mods/review; do rsync -a --delete "$src/shared/icons/pierre/" "$src/$d/icons/pierre/"; done
for d in mods/t4-files extras/mods/review; do rsync -a --delete "$src/shared/icons/tree/" "$src/$d/icons/tree/"; done
# What shared modules draw from the mod's own icons/ (they name `${mod}/icons/…`), for the mods that pass them: menu-row.js's
# submenu chevron, project.js's plain folder, status-mark.js's working circle, panel-states.js's loader. The last two also go
# to the mods that draw them themselves. Herdr's own are drawn at 2, not the layout's 1.75 (check.sh).
share_icon() { f=$1; shift; for d; do mkdir -p "$src/$d/icons"; cp "$src/shared/icons/ui/$f.svg" "$src/$d/icons/"; done; }
share_icon chevron-right mods/t4-files extras/mods/review
share_icon folder mods/t4-agents mods/t4-picker mods/t4-spaces mods/t4-new-menu mods/t4-tabs mods/t4-menu
share_icon circle-dashed mods/t4-pane mods/t4-agents mods/t4-tabs mods/t4-picker mods/t4-chrome extras/mods/pulls-review extras/mods/review mods/t4-pulls mods/t4-issues
share_icon loader-circle mods/t4-files extras/mods/review extras/mods/asciicn-wallpaper mods/t4-pulls mods/t4-issues
# Review's shared path menu draws the same artwork from its own folder, including the standalone extra.
for icon in finder vscode vscodium cursor zed app-window external-link folder-open copy at-sign check arrow-left refresh-cw; do cp "$src/mods/t4-files/icons/$icon.svg" "$src/extras/mods/review/icons/$icon.svg"; done

rsync -a --delete $gen "$src/mods/t4-actions/" "$actions/mods/t4-actions/"
# Their jsconfig.json (each person's own, never copied) includes these, and no mod folder ships them.
for r in "$actions" "$review"; do mkdir -p "$r/types"; cp "$src"/types/*.d.ts "$r/types/"; done
# The Review extra (pulls-review and review): config.json is the person's own, so it is never shipped or deleted.
for m in pulls-review review; do rsync -a --delete $gen --exclude config.json "$src/extras/mods/$m/" "$review/mods/$m/"; done
"$src/scripts/update.sh"
