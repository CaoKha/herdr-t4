#!/bin/sh
# After editing this repo: copy t3-actions and the Review extra to their standalone repos, then update the local Herdr App (update.sh).
# Real copies, not symlinks: Herdr App doesn't load a mod's own SVGs through a symlink.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
actions=${HERDR_T3_ACTIONS:-$src/../herdr-t3-actions}
review=${HERDR_PULLS_REVIEW:-$src/../herdr-pulls-review}
gen="--exclude gpui-kit.d.ts --exclude jsconfig.json"

# shared/ holds one source for what several mods use; a mod can't import outside its folder, so each gets a copy.
share() { f=$1; shift; for d; do cp "$src/shared/$f.js" "$src/$d/"; done; }
share name mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-picker mods/t3-menu
share program mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-picker mods/t3-menu mods/t3-actions
share tree mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-picker mods/t3-actions
share status-mark mods/t3-pane mods/t3-agents mods/t3-tabs mods/t3-picker mods/t3-chrome extras/mods/pulls-review
share project mods/t3-agents mods/t3-picker mods/t3-spaces mods/t3-new-menu mods/t3-tabs mods/t3-actions mods/t3-menu
share projects mods/t3-tabs mods/t3-new-menu
share new-space mods/t3-spaces mods/t3-new-menu
share tip mods/t3-menu mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-picker mods/t3-chrome mods/t3-spaces mods/t3-actions mods/t3-home mods/t3-new-menu mods/t3-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
share details mods/t3-agents mods/t3-tabs extras/mods/pulls-review
share measured-text mods/t3-actions mods/t3-chrome mods/t3-tabs
share tab mods/t3-tabs mods/t3-chrome
share agent-step mods/t3-home mods/t3-tabs
share motion mods/t3-agents mods/t3-spaces mods/t3-actions mods/t3-pulls mods/t3-issues
share focus extras/mods/review mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-chrome mods/t3-spaces mods/t3-actions mods/t3-home mods/t3-new-menu mods/t3-picker mods/t3-files extras/mods/pulls-review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
share list mods/t3-chrome mods/t3-tabs mods/t3-agents mods/t3-pane mods/t3-actions mods/t3-menu mods/t3-new-menu mods/t3-picker mods/t3-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t3-issues mods/t3-pulls
share zoom mods/t3-agents mods/t3-tabs mods/t3-picker
share space-arrival mods/t3-agents mods/t3-tabs mods/t3-picker mods/t3-menu mods/t3-spaces mods/t3-new-menu mods/t3-actions
share sidebar mods/t3-chrome mods/t3-tabs mods/t3-spaces mods/t3-agents
share layout-settings mods/t3-actions mods/t3-agents mods/t3-chrome mods/t3-files mods/t3-home mods/t3-issues mods/t3-menu mods/t3-new-menu mods/t3-pane mods/t3-picker mods/t3-pulls mods/t3-spaces mods/t3-tabs extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper
share store mods/t3-agents mods/t3-tabs mods/t3-pane mods/t3-chrome mods/t3-spaces mods/t3-actions mods/t3-home mods/t3-new-menu mods/t3-picker mods/t3-menu mods/t3-files extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
share pins mods/t3-agents mods/t3-tabs mods/t3-menu
share menu mods/t3-agents mods/t3-spaces mods/t3-tabs mods/t3-pane
share panel mods/t3-chrome mods/t3-tabs mods/t3-actions mods/t3-files extras/mods/pulls-review extras/mods/review mods/t3-pulls mods/t3-issues
share terminal-context mods/t3-tabs mods/t3-actions mods/t3-files mods/t3-chrome extras/mods/pulls-review extras/mods/review mods/t3-pulls mods/t3-issues
share surfaces mods/t3-chrome mods/t3-tabs mods/t3-actions mods/t3-files extras/mods/pulls-review extras/mods/review mods/t3-pulls mods/t3-issues
share scroll-strip mods/t3-tabs mods/t3-chrome
share submenu mods/t3-files mods/t3-actions extras/mods/review
share git mods/t3-agents mods/t3-picker mods/t3-spaces mods/t3-new-menu mods/t3-tabs mods/t3-actions mods/t3-chrome mods/t3-files mods/t3-menu mods/t3-pulls mods/t3-issues extras/mods/pulls-review extras/mods/review
share review-git mods/t3-actions extras/mods/pulls-review extras/mods/review
share review-menu mods/t3-actions extras/mods/review
share review-scope mods/t3-actions extras/mods/review
share pierre-icons mods/t3-files mods/t3-chrome extras/mods/review
share pierre-icons-data mods/t3-files mods/t3-chrome extras/mods/review
share file-tree mods/t3-files extras/mods/review
share file-listing mods/t3-files extras/mods/review
share menus mods/t3-files extras/mods/review
share nav-column mods/t3-files extras/mods/review mods/t3-pulls mods/t3-issues
share menu-row mods/t3-pane mods/t3-files mods/t3-actions mods/t3-chrome mods/t3-menu mods/t3-tabs extras/mods/review extras/mods/asciicn-wallpaper extras/mods/pulls-review mods/t3-issues mods/t3-pulls
share open-in mods/t3-files mods/t3-actions extras/mods/review
share panel-states mods/t3-files extras/mods/review mods/t3-pulls mods/t3-issues
share color mods/t3-menu mods/t3-actions mods/t3-agents mods/t3-spaces mods/t3-tabs mods/t3-pane mods/t3-chrome mods/t3-files mods/t3-home mods/t3-new-menu mods/t3-picker extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
share button mods/t3-menu mods/t3-actions mods/t3-agents mods/t3-spaces mods/t3-tabs mods/t3-pane mods/t3-chrome mods/t3-files mods/t3-new-menu extras/mods/pulls-review extras/mods/review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
share trigger mods/t3-actions mods/t3-chrome mods/t3-pane mods/t3-tabs mods/t3-spaces mods/t3-agents mods/t3-files extras/mods/review extras/mods/asciicn-wallpaper extras/mods/pulls-review mods/t3-pulls mods/t3-issues
share popup-menu mods/t3-files mods/t3-actions extras/mods/review
share titlebar mods/t3-chrome mods/t3-actions
share palette mods/t3-home mods/t3-chrome mods/t3-new-menu mods/t3-picker mods/t3-pulls mods/t3-issues
share images mods/t3-pulls mods/t3-issues
share pictures mods/t3-pulls mods/t3-issues
share code mods/t3-files mods/t3-pulls mods/t3-issues
share github mods/t3-pulls mods/t3-issues
share installed mods/t3-pulls mods/t3-issues extras/mods/review
share inline-menu mods/t3-pulls mods/t3-issues
share ago mods/t3-actions extras/mods/review mods/t3-pulls mods/t3-issues
share shelf mods/t3-actions mods/t3-pulls mods/t3-issues
share segmented mods/t3-pulls mods/t3-issues
share field mods/t3-files mods/t3-pulls mods/t3-issues
share known-agents mods/t3-tabs mods/t3-menu
share paging mods/t3-pulls mods/t3-issues
share page mods/t3-pulls mods/t3-issues
share open-url mods/t3-pulls mods/t3-issues extras/mods/pulls-review extras/mods/review
share composer mods/t3-pulls mods/t3-issues
# The checks' fake elements and loader, beside each mod's checks: a standalone repo has no shared/.
share check-kit mods/t3-actions mods/t3-chrome mods/t3-files mods/t3-new-menu mods/t3-pane mods/t3-picker mods/t3-spaces mods/t3-tabs extras/mods/pulls-review extras/mods/review mods/t3-pulls mods/t3-issues
# The file tree's icons (pierre-icons.js's, scripts/vendor-files-icons.ts makes them; a folder's two): each mod draws only its own.
for d in mods/t3-files mods/t3-chrome extras/mods/review; do rsync -a --delete "$src/shared/icons/pierre/" "$src/$d/icons/pierre/"; done
for d in mods/t3-files extras/mods/review; do rsync -a --delete "$src/shared/icons/tree/" "$src/$d/icons/tree/"; done
# What shared modules draw from the mod's own icons/ (they name `${mod}/icons/…`), for the mods that pass them: menu-row.js's
# submenu chevron, project.js's plain folder, status-mark.js's working circle, panel-states.js's loader. The last two also go
# to the mods that draw them themselves. Herdr's own are drawn at 2, not the layout's 1.75 (check.sh).
share_icon() { f=$1; shift; for d; do mkdir -p "$src/$d/icons"; cp "$src/shared/icons/ui/$f.svg" "$src/$d/icons/"; done; }
share_icon chevron-right mods/t3-files mods/t3-actions extras/mods/review
share_icon folder mods/t3-agents mods/t3-picker mods/t3-spaces mods/t3-new-menu mods/t3-tabs mods/t3-menu
share_icon circle-dashed mods/t3-pane mods/t3-agents mods/t3-tabs mods/t3-picker mods/t3-chrome extras/mods/pulls-review extras/mods/review mods/t3-pulls mods/t3-issues
share_icon loader-circle mods/t3-files extras/mods/review extras/mods/asciicn-wallpaper mods/t3-pulls mods/t3-issues
# Open in's app artwork, the ones Details uses, copied into Files' own folder.
for icon in finder vscode vscodium cursor zed app-window; do cp "$src/mods/t3-actions/icons/$icon.svg" "$src/mods/t3-files/icons/$icon.svg"; done
# Review's shared path menu draws the same artwork from its own folder, including the standalone extra.
for icon in finder vscode vscodium cursor zed app-window external-link folder-open copy at-sign check arrow-left refresh-cw; do cp "$src/mods/t3-files/icons/$icon.svg" "$src/extras/mods/review/icons/$icon.svg"; done

rsync -a --delete $gen "$src/mods/t3-actions/" "$actions/mods/t3-actions/"
# Their jsconfig.json (each person's own, never copied) includes these, and no mod folder ships them.
for r in "$actions" "$review"; do mkdir -p "$r/types"; cp "$src"/types/*.d.ts "$r/types/"; done
# The Review extra (pulls-review and review): config.json is the person's own, so it is never shipped or deleted.
for m in pulls-review review; do rsync -a --delete $gen --exclude config.json "$src/extras/mods/$m/" "$review/mods/$m/"; done
"$src/scripts/update.sh"
