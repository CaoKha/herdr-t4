#!/bin/sh
# Puts this checkout into a Herdr App home: the layout, its mods and keys, and the extras already installed there.
# Real copies, not symlinks: Herdr App doesn't load a mod's own SVGs through a symlink.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
app=${HERDR_APP_HOME:-$HOME/.config/herdr-app}
layout="$app/layouts/herdr-t4.json"
keys="$app/keys.json"
# Off macOS cmd is Super, which desktops keep for themselves: Linux gets the same bindings on ctrl-alt.
src_keys="$src/keys.json"
[ "${HERDR_T4_PLATFORM:-$(uname -s)}" != Linux ] || src_keys="$src/keys.linux.json"
# --without-chat takes the chat out, and later updates leave it out until --with-chat.
want_chat=
case "${1-}" in
  ('') ;;
  (--with-chat) want_chat=true ;;
  (--without-chat) want_chat=false ;;
  (*) echo "usage: update.sh [--with-chat | --without-chat]" >&2; exit 2 ;;
esac

# The checks run from the repo: they aren't sent, and -s lets --delete take an older update's copies.
copy_mod() {
  rsync -a --delete --exclude gpui-kit.d.ts --exclude jsconfig.json '--filter=-s_check*.cjs' "$@"
}

for tool in jq rsync; do command -v "$tool" >/dev/null || { echo "update needs $tool" >&2; exit 1; }; done
[ -d "$app" ] || { echo "no Herdr App home at $app" >&2; exit 1; }

# Hold the lock from the first installed-file read to the last write.
lock="$app/.herdr-t4-update.lock"
if ! mkdir "$lock" 2>/dev/null; then
  if [ -d "$lock" ]; then
    printf '%s\n' "Herdr T4 update already active or interrupted: $lock" \
      'If interrupted, remove this empty lock directory after all update and rsync processes for this home have exited.' >&2
  else
    printf '%s\n' "cannot create Herdr T4 update lock: $lock" >&2
  fi
  exit 1
fi
staging=
layout_tmp=
keys_tmp=
host_tmp=
cfg_tmp=
cleanup() {
  [ -z "$layout_tmp" ] || rm -f "$layout_tmp"
  [ -z "$keys_tmp" ] || rm -f "$keys_tmp"
  [ -z "$host_tmp" ] || [ ! -d "$host_tmp" ] || rm -rf "$host_tmp"
  [ -z "$cfg_tmp" ] || rm -f "$cfg_tmp"
  [ -z "$staging" ] || rm -rf "$staging"
  rmdir "$lock"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
staging=$(mktemp -d "${TMPDIR:-/tmp}/herdr-t4-update.XXXXXX")
printf '%s\n' '{}' > "$staging/empty.json"

require_object() {
  if ! jq -es 'length == 1 and (.[0] | type == "object")' "$1" >/dev/null; then
    printf '%s\n' "expected exactly one JSON object, nothing changed: $2" >&2
    exit 1
  fi
}

snapshot() {
  if [ -e "$1" ] || [ -L "$1" ]; then
    if [ ! -f "$1" ] || ! cp -p "$1" "$2"; then
      printf '%s\n' "cannot read configuration, nothing changed: $1" >&2
      exit 1
    fi
    require_object "$2" "$1"
  fi
}

# Validate and merge the snapshots before copying anything. A missing file has no saved choices.
snapshot "$layout" "$staging/layout.old"
snapshot "$keys" "$staging/keys.old"
layout_input="$staging/layout.old"
keys_input="$staging/keys.old"
[ -f "$layout_input" ] || layout_input="$staging/empty.json"
[ -f "$keys_input" ] || keys_input="$staging/empty.json"
require_object "$src_keys" "$src_keys"

# The chat (chat/): its mods, and its host, which runs its TypeScript on Node 24.2+ (import.meta.main). The host is copied per build under
# data/herdr-t4/chat: a running chat keeps loading the code it started with. herdr-chat's own install owns the same mods
# (marked .herdr-chat): it is left as it is.
chat_home="$app/data/herdr-t4/chat"
chat_off="$app/data/herdr-t4/no-chat"
tpl_dir="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/templates"
theirs=false
if [ -f "$app/mods/chat/.herdr-chat" ] || [ -f "$app/mods/new-chat/.herdr-chat" ]; then theirs=true; fi
remove_chat=false
if [ "$theirs" = false ] && { [ "$want_chat" = false ] || { [ -z "$want_chat" ] && [ -f "$chat_off" ]; }; }; then remove_chat=true; fi
# The new chat's host (chat-host/, Rust), built per source under data/herdr-t4/chat-host/<sum>: a running chat keeps the
# binary it started with. Its chats' registry is data/herdr-t4/chats.
host_home="$app/data/herdr-t4/chat-host"
t4_chats="$app/data/herdr-t4/chats"
# The builds the new chat's running hosts run, one name per line: a registry's pid running `t4-chat-host serve` (or
# `run`, a sub-agent's). By
# name: the registry's path is the real one, and this home's may go through a symlink.
t4_hosts_running() {
  for f in "$t4_chats"/*.json; do
    [ -f "$f" ] || continue
    jq -r 'select(.pid and .exe) | "\(.pid) \(.exe)"' "$f" 2>/dev/null || :
  done | while read -r pid exe; do
    ! ps -o args= -p "$pid" 2>/dev/null | grep -qE 't4-chat-host (serve|run)' || basename "$(dirname "$exe")"
  done
}
# A chat's host still running: its registry's pid runs the host (a crash leaves the pid, which another program may get).
chat_running() {
  [ -z "$(t4_hosts_running)" ] || return 0
  for f in "$app"/data/herdr-chat/chats/*.json; do
    [ -f "$f" ] || continue
    pid=$(jq -r '.pid // empty' "$f" 2>/dev/null) || continue
    [ -n "$pid" ] && ps -o args= -p "$pid" 2>/dev/null | grep -q 'host/main\.[jt]s' && return 0
  done
  return 1
}
# The builds a running chat's host uses (data/herdr-chat/chats, its registry).
live_builds() {
  for f in "$app"/data/herdr-chat/chats/*.json; do
    [ ! -f "$f" ] || jq -r 'select(.pid and .build) | "\(.build) \(.pid)"' "$f" 2>/dev/null || :
  done | while read -r b pid; do ! kill -0 "$pid" 2>/dev/null || printf '%s\n' "$b"; done
}
# A running chat's pane would lose its mod.
if [ "$remove_chat" = true ] && { [ -e "$app/mods/chat" ] || [ -e "$app/mods/new-chat" ] || [ -e "$host_home" ]; } && chat_running; then
  echo "chat: a chat is still running, nothing changed: close your chats, then run update.sh --without-chat again" >&2
  exit 1
fi
# The choice first: an update stopped later (a conflict) and run again does what was asked.
if [ "$want_chat" = false ]; then
  mkdir -p "$app/data/herdr-t4"
  : > "$chat_off"
elif [ "$want_chat" = true ]; then
  rm -f "$chat_off"
fi
removed_keys=
if [ "$remove_chat" = true ]; then
  # Its keys go too, the person's own included: they'd open nothing. Each is said, so it can be put back.
  drop='def drop: type == "string" and (. == "mod.open:new-chat" or startswith("new-chat."));'
  removed_keys=$(jq -r "$drop"'
    to_entries[] | .key as $s
    | if $s == "mod:new-chat" then "removed: the \($s) section"
      elif (.value | type) == "object" then .value | to_entries[] | select(.value | drop) | "removed: \(.key) = \(.value) in \($s)"
      else empty end' "$keys_input")
  strip="$drop"'del(.["mod:new-chat"]) | map_values(if type == "object" then with_entries(select(.value | drop | not)) else . end)'
  jq "$strip" "$src_keys" > "$staging/src-keys.json"
  jq "$strip" "$keys_input" > "$staging/keys-input.json"
  src_keys="$staging/src-keys.json"
  keys_input="$staging/keys-input.json"
fi

# New chat's key, which older versions bound: a tab's + menu starts chats now. Only the binding they shipped goes.
retired='def retired: .key as $k | ($k == "cmd-i" or $k == "ctrl-alt-i") and .value == "mod.open:new-chat";'
removed_keys="$removed_keys$(jq -r "$retired"'.["layout:herdr-t4"]? | objects | to_entries[] | select(retired)
  | "\nremoved: \(.key) = \(.value) in layout:herdr-t4 (a tab'"'"'s + menu starts a chat now)"' "$keys_input")"
removed_keys=${removed_keys#"
"}
jq "$retired"'if (.["layout:herdr-t4"]? | type) == "object" then .["layout:herdr-t4"] |= with_entries(select(retired | not)) else . end' "$keys_input" > "$staging/keys-retired.json"
keys_input="$staging/keys-retired.json"

# The repo's bindings win in sections it owns. Keep the user's other bindings and report the differences.
if ! jq -e --slurpfile new "$src_keys" '
  reduce ($new[0] | to_entries[]) as $e (.; .[$e.key] = ((.[$e.key] // {}) + $e.value))
' "$keys_input" > "$staging/keys.new"; then
  printf '%s\n' "cannot merge bindings, nothing changed: $keys" >&2
  exit 1
fi
key_changes=$(jq -r --slurpfile new "$src_keys" '
  . as $old | $new[0] | to_entries[] | .key as $s | .value as $n | ($old[$s] // {}) | to_entries[]
  | .key as $k | .value as $v
  | if $n | has($k) | not then "kept, not in the repo: \($k) = \($v) in \($s)"
    elif $n[$k] != $v then "replaced: \($k) = \($v), now \($n[$k]) in \($s)"
    else empty end
' "$keys_input")

# Stop on a competing save even though the updater lock excludes other updater processes.
# $4 compares the snapshot with the file now: byte for byte unless given.
same_bytes() { cmp -s "$1" "$2"; }
# t4-chrome writes two fields of the installed layout itself, fitted to the brand row: the macOS window buttons' height and the
# sidebar's minimum (docs/internals/storage.md). Its new copy loads while this runs and writes them, which is no save of the
# person's: the replacement takes the repo's values and it fits them again. A save is a difference in anything else.
same_layout() {
  same_bytes "$1" "$2" && return 0
  own='del(.traffic_lights[1]?) | (.. | objects | select(.id? == "sidebar")) |= del(.min)'
  was=$(jq -cS "$own" "$1" 2>/dev/null) && now=$(jq -cS "$own" "$2" 2>/dev/null) && [ "$was" = "$now" ]
}
check_unchanged() {
  if [ -f "$2" ]; then
    if [ -f "$1" ] && "${4:-same_bytes}" "$2" "$1"; then return 0; fi
  elif [ ! -e "$1" ] && [ ! -L "$1" ]; then
    return 0
  fi
  printf '%s\n' "configuration changed during update, kept as is: $1" \
    'Mods and previously installed themes were already updated.' "$3" \
    'Run update.sh again after saving your changes.' >&2
  exit 1
}

prepare_replacement() {
  mode_from="$1"
  [ ! -f "$2" ] || mode_from="$2"
  mode=$(stat -c '%a' "$mode_from" 2>/dev/null || stat -f '%Lp' "$mode_from")
  cat "$1" > "$3"
  chmod "$mode" "$3"
}

chat=false
chat_note=
chat_lines=
# A chat that can't be installed now keeps the copy an earlier update installed, if any.
chat_skip() {
  if [ -f "$app/mods/new-chat/main.js" ]; then chat_note="chat: kept at its installed version, $1"; else chat_note="chat: not installed, $1"; fi
}
# The node itself, not a version manager's shim: a shim picks its version by the folder a chat starts in.
node_ok() {
  node=$(command -v node) && node=$("$node" -e 'const [a, b] = process.versions.node.split(".").map(Number); if (a < 24 || (a === 24 && b < 2)) process.exit(1); process.stdout.write(process.execPath)' 2>/dev/null)
}
if [ "$theirs" = true ] && [ -f "$chat_off" ]; then
  chat_note="chat: herdr-chat's own install has it, left as it is; this layout's stays off until update.sh --with-chat"
elif [ "$theirs" = true ]; then
  chat_note="chat: herdr-chat's own install has it, left as it is; for this layout's, run its install.sh --uninstall, then update.sh again"
elif [ "$remove_chat" = true ]; then
  chat_note="chat: off; update.sh --with-chat brings it back"
elif ! node_ok; then
  chat_skip "it needs Node 24.2 or newer on PATH"
elif ! hc=$(command -v hc); then
  chat_skip "it needs herdr-core's hc on PATH"
else
  host_stage="$staging/chat-host"
  mkdir "$host_stage"
  cp -R "$src/chat/host" "$src/chat/bin" "$src/chat/package.json" "$src/chat/package-lock.json" "$host_stage/"
  chat_build=$("$node" -e 'import(require("node:url").pathToFileURL(process.argv[1]).href).then((m) => process.stdout.write(m.hostBuild().build))' "$host_stage/host/build.ts") ||
    { echo "chat: can't read its host's build, nothing changed" >&2; exit 1; }
  # The folder: the host's build, and a sum of the rest it runs (bin/, its packages), so a change to either is a new one.
  chat_dir="$chat_build-$(cat "$host_stage"/bin/* "$host_stage/package.json" "$host_stage/package-lock.json" | cksum | cut -d' ' -f1)"
  if [ -d "$chat_home/$chat_dir" ]; then
    chat=true
  else
    # The packages of an installed build with the same lock, else npm's.
    for d in "$chat_home"/*/; do
      [ -d "${d}node_modules" ] && cmp -s "${d}package-lock.json" "$host_stage/package-lock.json" || continue
      cp -R "${d}node_modules" "$host_stage/"
      break
    done
    if [ -d "$host_stage/node_modules" ] || (cd "$host_stage" && npm ci --omit=dev --no-audit --no-fund --loglevel=error) >&2; then
      chat=true
    else
      chat_skip "npm ci failed (above)"
    fi
  fi
fi

# The new chat's host: the build for this source, else cargo builds it, in a cache the next build reuses (outside the
# app, which a refused update leaves as it was).
host=false
host_target="${XDG_CACHE_HOME:-$HOME/.cache}/herdr-t4/chat-host-target"
host_note=
if [ "$remove_chat" = false ]; then
  host_sum=$(cd "$src/chat-host" && find Cargo.toml Cargo.lock src -type f | LC_ALL=C sort | xargs cat | cksum | cut -d' ' -f1)
  if [ -x "$host_home/$host_sum/t4-chat-host" ]; then
    host=true
  elif ! cargo=$(command -v cargo || command -v "$HOME/.cargo/bin/cargo"); then
    if [ -e "$host_home/current" ]; then host_note="chat host: the one installed before stays, Rust's cargo isn't on PATH to build this one"
    else host_note="chat host: not built, Rust's cargo isn't on PATH: a tab's + menu starts terminal UIs, and sub-agents stay on herdr-chat's host"; fi
  elif echo "chat host: building it with cargo" >&2 && "$cargo" build --release --locked --quiet --manifest-path "$src/chat-host/Cargo.toml" --target-dir "$host_target" >&2; then
    host=true
  else
    host_note="chat host: cargo build failed (above), the one installed before stays"
  fi
fi

# The new chat's block takes its commands: it stays while a host build is installed.
t4_chat=false
if [ "$remove_chat" = false ] && { [ "$host" = true ] || [ -e "$host_home/current" ]; }; then t4_chat=true; fi

# Keep the theme, valid stack selections, focus ring color and blocks for installed extras.
# The Review bar keeps its props and goes right before tabs-end. Its companion page goes in panel-body.
# The new-chat block takes the chat's commands (Continue as chat, its launcher key): it stays while a new-chat is installed.
review_extra=false
theme_export=false
chat_block=$chat
if [ -d "$app/mods/pulls-review" ]; then review_extra=true; fi
if [ -d "$app/mods/t4-theme-export" ]; then theme_export=true; fi
if [ -d "$app/mods/new-chat" ] && [ "$remove_chat" = false ]; then chat_block=true; fi
require_object "$src/layouts/herdr-t4.json" "$src/layouts/herdr-t4.json"
jq -e --slurpfile old "$layout_input" --argjson review_extra "$review_extra" --argjson theme_export "$theme_export" --argjson chat_block "$chat_block" --argjson t4_chat "$t4_chat" '
    $old[0] as $old
  | [$old | .. | objects | .focus? | objects | .color][0] as $c
  | ([$old | .. | objects | select((.id | strings) and .active) | {(.id): .active}] | add // {}) as $active
  | ([$old | .. | objects | select(.content?.mod? == "pulls-review")][0]) as $review
  | ([$old | .. | objects | select(.content?.mod? == "t4-theme-export")][0]) as $export
  | (if $old.theme then .theme = $old.theme else . end)
  | (.. | objects | .focus? | objects | .color) |= ($c // .)
  | (if $review_extra and $review then (.. | objects | select(.id? == "tabs-row") | .children) |= ((map(.id) | index("tabs-end")) as $i | .[0:$i] + [$review] + .[$i:]) else . end)
  | (if $theme_export and $export then (.. | objects | select(.id? == "work") | .children) |= (. + [$export]) else . end)
  | (if $chat_block then . else .floating |= map(select(.content?.mod? != "new-chat")) end)
  | (if $t4_chat then . else .floating |= map(select(.content?.mod? != "t4-chat")) end)
  | (if $review_extra then (.. | objects | select(.id? == "panel-body") | .children) |= (. + [{ id: "review", type: "block", content: { mod: "review" } }]) else . end)
  | (.. | objects | select((.id | strings) and .type == "stack")) |= (
      $active[.id] as $choice | if $choice and any(.children[]?; .id == $choice) then .active = $choice else . end
    )' "$src/layouts/herdr-t4.json" > "$staging/layout.new"

# Herdr App can fall back to its own layout if a mod named in this one is missing.
used_mods=$(jq -r '
  [(.terminal_menu, .toast), (.. | objects | .mod?)] | map(strings | select(startswith("frame-") | not)) | unique[]
' "$staging/layout.new")
missing=$(printf '%s\n' "$used_mods" | while IFS= read -r m; do
  [ -n "$m" ] || continue
  dir="$app/mods/$m"
  # A copied mod's main.js must come from the source, since rsync deletes stale installed files.
  case "$m" in
    (t4-*) [ ! -d "$src/mods/$m" ] || dir="$src/mods/$m" ;;
  esac
  case "$m" in
    (review|pulls-review) [ "$review_extra" = false ] || dir="$src/extras/mods/$m" ;;
    (t4-theme-export) [ "$theme_export" = false ] || dir="$src/extras/mods/$m" ;;
    (new-chat) [ "$chat" = false ] || dir="$src/chat/herdr-app/mods/$m" ;;
    (asciicn-wallpaper) [ ! -d "$dir" ] || dir="$src/extras/mods/$m" ;;
  esac
  [ -f "$dir/main.js" ] || printf '%s\n' "$dir/main.js"
done)
if [ -n "$missing" ]; then
  printf '%s\n' 'missing mod entry files, nothing changed:' "$missing" >&2
  exit 1
fi

mkdir -p "$app/mods" "$app/layouts"
# Stage on the destination filesystems before copying any mod, so a failure here leaves the install as it was.
# Check both originals before publishing either replacement.
layout_tmp=$(mktemp "$app/layouts/.herdr-t4-update.XXXXXX")
keys_tmp=$(mktemp "$app/.herdr-t4-keys.XXXXXX")
prepare_replacement "$staging/layout.new" "$staging/layout.old" "$layout_tmp"
prepare_replacement "$staging/keys.new" "$staging/keys.old" "$keys_tmp"
# One mod at a time: other t4-* folders in the app (yours, a test's) are left alone.
for d in "$src"/mods/t4-*/; do copy_mod "$d" "$app/mods/$(basename "$d")/"; done
# The Review extra (pulls-review and review): config.json is the person's own, so it is never shipped or deleted.
if [ "$review_extra" = true ]; then
  for m in pulls-review review; do copy_mod --exclude config.json "$src/extras/mods/$m/" "$app/mods/$m/"; done
fi
[ "$theme_export" = false ] || copy_mod "$src/extras/mods/t4-theme-export/" "$app/mods/t4-theme-export/"
[ ! -d "$app/mods/asciicn-wallpaper" ] || copy_mod "$src/extras/mods/asciicn-wallpaper/" "$app/mods/asciicn-wallpaper/"
# The agents' paths, for the chats' hosts and the templates: a terminal Herdr starts may lack the login PATH, and so may the
# shell this runs in (sync.sh's): one not found keeps the path recorded before while it's there.
known=$(cat "$app/mods/chat/config.json" "$host_home/agents.json" 2>/dev/null | jq -cs 'map(objects) | add // {}' 2>/dev/null || echo '{}')
agents='{}'
for a in pi claude codex agy omp devin; do
  p=$(command -v "$a" || :)
  [ -n "$p" ] || { p=$(printf '%s' "$known" | jq -r --arg a "$a" '.[$a] // empty' 2>/dev/null || :); [ -x "$p" ] || p=; }
  [ -z "$p" ] || agents=$(printf '%s' "$agents" | jq -c --arg a "$a" --arg p "$p" '.[$a] = $p')
done
if [ "$chat" = true ]; then
  # What an interrupted update left: a build being copied in or deleted.
  rm -rf "$chat_home"/.build.* "$chat_home"/.gone.*
  if [ ! -d "$chat_home/$chat_dir" ]; then
    # Copied beside it first, then renamed: a build folder is whole or absent.
    mkdir -p "$chat_home"
    host_tmp=$(mktemp -d "$chat_home/.build.XXXXXX")
    cp -R "$host_stage/." "$host_tmp"
    mv "$host_tmp" "$chat_home/$chat_dir"
  fi
  cfg="$app/mods/chat/config.json"
  [ ! -f "$cfg" ] || cp "$cfg" "$staging/chat-config.old"
  [ -f "$staging/chat-config.old" ] || printf '%s\n' '{}' > "$staging/chat-config.old"
  for m in chat new-chat; do copy_mod --exclude config.json "$src/chat/herdr-app/mods/$m/" "$app/mods/$m/"; done
  # config.json is this computer's, never shipped.
  cfg_tmp=$(mktemp "$app/mods/chat/.config.XXXXXX")
  jq -n --arg host "$chat_home/$chat_dir/bin/herdr-chat-host" --arg node "$node" --arg hc "$hc" --arg build "$chat_build" \
    --arg version "$(jq -r .version "$src/chat/package.json")" --argjson at "$("$node" -p 'Date.now()')" --argjson agents "$agents" \
    '{ host: $host, node: $node, hc: $hc, version: $version, build: $build, installedAt: $at } + $agents' > "$cfg_tmp"
  mv "$cfg_tmp" "$cfg"
  cfg_tmp=
  # An older build goes once no chat's host runs it (data/herdr-chat/chats, its registry), nor may be starting on it: the
  # one the config.json before this named stays until the next update.
  live=$(live_builds)
  prev=$(jq -r '.host // empty' "$staging/chat-config.old")
  prev=${prev%/bin/herdr-chat-host}
  for d in "$chat_home"/*/; do
    n=$(basename "$d")
    if [ -L "${d%/}" ] || [ "$n" = "$chat_dir" ] || [ "$n" = "${prev##*/}" ] || printf '%s\n' "$live" | grep -qxF "${n%%-*}"; then continue; fi
    mv "$d" "$chat_home/.gone.$n" && rm -rf "$chat_home/.gone.$n"
  done
  # current: the build a new sub-agent starts on, named by the hc templates.
  ln -sfn "$chat_dir" "$chat_home/current"
fi
if [ "$host" = true ]; then
  mkdir -p "$host_home"
  rm -rf "$host_home"/.build.* "$host_home"/.gone.*
  if [ ! -d "$host_home/$host_sum" ]; then
    host_tmp=$(mktemp -d "$host_home/.build.XXXXXX")
    cp "$host_target/release/t4-chat-host" "$host_tmp/"
    mv "$host_tmp" "$host_home/$host_sum"
  fi
  # A new chat starts current's host.
  ln -sfn "$host_sum" "$host_home/current"
  printf '%s\n' "$agents" > "$host_home/.agents.json" && mv "$host_home/.agents.json" "$host_home/agents.json"
  # An older build goes once no chat's host runs it.
  live=$(t4_hosts_running)
  for d in "$host_home"/*/; do
    n=$(basename "$d")
    [ "$n" != "$host_sum" ] && [ "$n" != current ] || continue
    ! printf '%s\n' "$live" | grep -qxF "$n" || continue
    mv "$d" "$host_home/.gone.$n" && rm -rf "$host_home/.gone.$n"
  done
fi
for t in "$src"/extras/themes/*.json; do [ ! -f "$app/themes/$(basename "$t")" ] || cp "$t" "$app/themes/"; done

config_pending='Layout and keys were not replaced.'
check_unchanged "$keys" "$staging/keys.old" "$config_pending"
check_unchanged "$layout" "$staging/layout.old" "$config_pending" same_layout
mv "$layout_tmp" "$layout"
layout_tmp=
# A save to keys.json may still land while the layout is being replaced.
check_unchanged "$keys" "$staging/keys.old" 'The layout JSON was also updated. Keys were not replaced.'
mv "$keys_tmp" "$keys"
keys_tmp=
cp "$src/layouts/herdr-t4.svg" "$app/layouts/"

# The chat's sub-agents, last, once the layout and keys are in: a file here belongs to the person, and failing to write it
# leaves the rest installed and says so.
chat_say() { chat_lines="${chat_lines}chat: $*
"; }
if [ "$chat" = true ]; then
  # hc templates: `hc run … pi-chat "<task>"` starts a sub-agent the person can open as a chat. They are the person's, one
  # set, so they name this home: its config.json and registry. A file of that name without the marker line is theirs.
  for a in $(printf '%s' "$agents" | jq -r 'keys[]'); do
    f="$tpl_dir/$a-chat.md"
    if [ -f "$f" ] && ! grep -qx 'installed-by: herdr-chat' "$f"; then continue; fi
    case $a in (pi) name=Pi ;; (claude) name="Claude Code" ;; (codex) name=Codex ;; (agy) name=Antigravity ;; (devin) name=Devin ;; (*) name=$a ;; esac
    # The new chat's host, once one is installed (this run's or an earlier one's).
    command="'$chat_home/current/bin/herdr-chat-subagent' --provider $a"
    [ ! -x "$host_home/current/t4-chat-host" ] || command="'$host_home/current/t4-chat-host' run --agent $a --program '$(printf '%s' "$agents" | jq -r --arg a "$a" '.[$a]')' --hc '$hc'"
    { mkdir -p "$tpl_dir" && cat > "$f"; } 2>/dev/null <<EOF || chat_say "couldn't write $f"
---
description: Use this for any $name sub-agent, so the person can open it as a chat in Herdr; \`hc run -- $a\` only when you need its terminal UI. Give it the task in hc run.
command: env 'HERDR_APP_HOME=$app' $command
installed-by: herdr-chat
---
You are a sub-agent: another agent started you with hc run and gave you the task below. Stay within it. The person may also write to you here.
EOF
  done
  # Pi's lock extension: a TUI doesn't write a session a chat has open, and labels its terminal with its session.
  pi_dir="${PI_CODING_AGENT_DIR:-$HOME/.pi/agent}"
  ext="$pi_dir/extensions/herdr-chat-lock.ts"
  if printf '%s' "$agents" | jq -e 'has("pi")' >/dev/null && [ -d "$pi_dir" ] && ! cmp -s "$src/chat/extension/herdr-chat-lock.ts" "$ext"; then
    if mkdir -p "$pi_dir/extensions" 2>/dev/null && cp "$src/chat/extension/herdr-chat-lock.ts" "$ext" 2>/dev/null; then
      chat_say "installed $ext (restart running Pi TUIs to load it)"
    else
      chat_say "couldn't install $ext"
    fi
  fi
fi
if [ "$remove_chat" = true ]; then
  # What an install put in: its mods and builds, the templates it marked and Pi's extension
  # while it's ours unchanged. The person's chat settings and chats' records in data/herdr-chat stay.
  for d in "$app/mods/chat" "$app/mods/new-chat" "$chat_home" "$host_home"; do
    [ ! -e "$d" ] || { rm -rf "$d" && chat_say "removed $d"; }
  done
  for f in "$tpl_dir"/*-chat.md; do
    [ -f "$f" ] && grep -qx 'installed-by: herdr-chat' "$f" && grep -qF "HERDR_APP_HOME=$app'" "$f" || continue
    if rm -f "$f"; then chat_say "removed $f"; else chat_say "couldn't remove $f"; fi
  done
  ext="${PI_CODING_AGENT_DIR:-$HOME/.pi/agent}/extensions/herdr-chat-lock.ts"
  if cmp -s "$src/chat/extension/herdr-chat-lock.ts" "$ext"; then
    if rm -f "$ext"; then chat_say "removed $ext (restart running Pi TUIs to unload it)"; else chat_say "couldn't remove $ext"; fi
  elif [ -f "$ext" ] && [ "$want_chat" = false ]; then
    chat_say "kept $ext: it isn't this version's, so it may be yours or another install's; delete it if nothing uses it"
  fi
fi
# The sub-agents note older updates put in the agents' instructions: the templates' descriptions say it now. herdr-chat's
# own install keeps its record there too.
if [ "$theirs" = false ] && [ -f "$app/data/herdr-chat/install-instructions.json" ]; then
  if ! command -v node >/dev/null; then
    chat_say "the old sub-agents note stays in your agents' instructions: taking it out needs node; run update.sh again with node on PATH"
  elif out=$(node "$src/scripts/remove-subagents-note.mjs" "$app" 2>&1); then
    [ -z "$out" ] || chat_lines="$chat_lines$(printf '%s\n' "$out" | sed 's/^/chat: /')
"
  else
    chat_say "the old sub-agents note wasn't taken out: $out"
  fi
fi
if [ -n "$key_changes" ]; then printf '%s\n' "$key_changes"; fi
if [ -n "$removed_keys" ]; then printf '%s\n' "$removed_keys"; fi
if [ -n "$chat_note" ]; then printf '%s\n' "$chat_note"; fi
if [ -n "$host_note" ]; then printf '%s\n' "$host_note"; fi
printf '%s' "$chat_lines" | grep . || :
