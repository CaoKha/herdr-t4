#!/bin/sh
# update.sh against a throwaway home: what the person chose stays, what's stale goes, and a bad file stops it before anything changes.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
worker=
trap '
  if [ -n "$worker" ]; then
    release
    wait "$worker" || :
  fi
  rm -rf "$tmp"
' EXIT
app="$tmp/home"
layout="$app/layouts/herdr-t4.json"
fail=0
# The cases below expect the cmd keys; the Linux one sets its own platform.
export HERDR_T4_PLATFORM=Darwin
# The chat's templates need hc: a stand-in. Node is the real one (taking the old sub-agents note out).
mkdir "$tmp/bin"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$tmp/bin/hc"
printf '%s\n' '#!/bin/sh' > "$tmp/bin/pi"
cp "$tmp/bin/pi" "$tmp/bin/claude"
chmod +x "$tmp/bin/hc" "$tmp/bin/pi" "$tmp/bin/claude"
# cargo builds the chat's host: a stand-in that puts a binary where --target-dir says, and logs each build.
cat > "$tmp/bin/cargo" <<'CARGO'
#!/bin/sh
t= manifest=
while [ $# -gt 0 ]; do
  case $1 in
    --target-dir) t=$2; shift ;;
    --manifest-path) manifest=$2; shift ;;
  esac
  shift
done
case $manifest in
  */chat-host/Cargo.toml) b=t4-chat-host ;;
  */android-host/Cargo.toml) b=t4-android-host ;;
  *) echo "unexpected manifest: $manifest" >&2; exit 1 ;;
esac
mkdir -p "$t/release" && printf '#!/bin/sh\n' > "$t/release/$b" && chmod +x "$t/release/$b" && echo build >> "$CARGO_LOG"
CARGO
chmod +x "$tmp/bin/cargo"
# It also writes into the agents' own folders (~/.claude, ~/.pi/agent) and herdr-core's templates: a throwaway home here.
# The node itself goes on PATH before HOME moves, since a version manager's shim reads HOME.
real_ps=$(command -v ps)
mkdir -p "$tmp/ps-bin"
{
printf '#!/bin/sh\n'
cat <<PS
case " \$* " in
  *" -ww -eo args= "*)
    if [ -f "$tmp/ps-mode" ]; then
      mode=\$(cat "$tmp/ps-mode")
      if [ "\$mode" = fail ]; then exit 1; fi
      if [ "\$mode" = current ]; then printf ' %s\n' "$app/data/herdr-t4/android-host/current/t4-android-host"; exit 0; fi
    fi
    if [ -f "$tmp/ps-fixture" ]; then cat "$tmp/ps-fixture"; exit 0; fi
    ;;
esac
exec "$real_ps" "\$@"
PS
} > "$tmp/ps-bin/ps"
chmod +x "$tmp/ps-bin/ps"
export PATH="$tmp/ps-bin:$tmp/bin:$(dirname "$(node -p process.execPath)"):$PATH" CARGO_LOG="$tmp/cargo.log"
# mise keeps its trust under HOME, so its other shims (jq) would refuse the config once HOME moves.
export MISE_TRUSTED_CONFIG_PATHS="${XDG_CONFIG_HOME:-$HOME/.config}/mise"
export HOME="$tmp/user" XDG_CONFIG_HOME="$tmp/user/.config"
unset PI_CODING_AGENT_DIR PI_CONFIG_DIR CLAUDE_CONFIG_DIR CODEX_HOME
mkdir -p "$HOME/.claude" "$HOME/.pi/agent" "$XDG_CONFIG_HOME/herdr-core/templates"
echo mine > "$XDG_CONFIG_HOME/herdr-core/templates/claude-chat.md"
ok() { "$@" || { echo "FAIL check-update: $*"; exit 1; }; }
is() {
  actual=$(jq -crS "$1" "$2")
  if [ "$actual" != "$3" ]; then
    echo "FAIL check-update: $1 in $2: expected $3, got $actual"
    fail=1
  fi
}
update() { HERDR_APP_HOME="$app" "$src/scripts/update.sh"; }
reject_preflight() {
  fixture=$1
  expected=$2
  before=$(mktemp -d "$tmp/before.XXXXXX")
  cp -R "$fixture/." "$before"
  if out=$(HERDR_APP_HOME="$fixture" "${4:-$src/scripts/update.sh}" 2>&1); then
    echo "FAIL check-update: $3 didn't stop the update"
    fail=1
  elif ! printf '%s\n' "$out" | grep -F "$expected" >/dev/null; then
    echo "FAIL check-update: $3 wasn't reported: $out"
    fail=1
  fi
  if ! diff -qr "$before" "$fixture" >/dev/null; then
    echo "FAIL check-update: the install changed despite $3"
    fail=1
  fi
}

mkdir -p "$app/mods/t4-tabs" "$app/mods/mine" "$app/mods/pulls-review" "$app/layouts" "$app/themes"
touch "$app/mods/t4-tabs/stale.js" "$app/mods/t4-tabs/check-old.cjs" "$app/mods/t4-tabs/jsconfig.json" "$app/mods/mine/main.js" "$app/themes/t3-code-dark.json"
echo '{"open":"herdr"}' > "$app/mods/pulls-review/config.json"
echo '{"global":{"a":"b"},"layout:herdr-t4":{"cmd-p":"old","cmd-x":"mine","cmd-i":"mod.open:new-chat","cmd-shift-e":"t4-tabs.files","cmd-j":"t4-tabs.files","cmd-k":"mod.open:new-chat"},"mod:new-chat":{"escape":"overlay.close"}}' > "$app/keys.json"
chmod 640 "$app/keys.json"
review='{"id":"my-review","type":"block","size":{"px":0},"window_drag":true,"content":{"mod":"pulls-review","props":{"block":"my-review","toggle":false}}}'
jq --argjson review "$review" '.theme = "win98" | (.. | objects | .focus? | objects | .color) = "accent"
  | (.. | objects | select(.id? == "tabs-row") | .children) |= (. + [$review])' "$src/layouts/herdr-t4.json" > "$layout"
chmod 644 "$layout"
mode() { stat -c '%a' "$1" 2>/dev/null || stat -f '%Lp' "$1"; }

# Stops first: the mods stay as they were.
# A mod the layout names that's neither here nor in the app: Herdr would start on its own layout instead.
reject_preflight "$app" workspace-status 'missing workspace-status'
empty_mod="$tmp/empty-mod"
mkdir -p "$empty_mod/mods/workspace-status"
reject_preflight "$empty_mod" workspace-status 'empty workspace-status'
mkdir "$app/mods/workspace-status"
touch "$app/mods/workspace-status/main.js"

for bad in broken empty multi wrong-root bad-section; do
  bad_home="$tmp/keys-$bad"
  mkdir "$bad_home"
  cp -R "$app/." "$bad_home"
  case "$bad" in
    (broken) printf '%s\n' '{' ;;
    (empty) : ;;
    (multi) printf '%s\n' '{}' '{}' ;;
    (wrong-root) printf '%s\n' '[]' ;;
    (bad-section) printf '%s\n' '{"layout:herdr-t4":"mine"}' ;;
  esac > "$bad_home/keys.json"
  reject_preflight "$bad_home" keys.json "$bad keys.json"
done

# The layout and keys can't be staged next to their files: stopped before any mod is copied, nothing left behind.
mkdir "$tmp/no-stage-bin" "$tmp/no-stage"
cp -R "$app/." "$tmp/no-stage"
real_mktemp=$(command -v mktemp)
cat > "$tmp/no-stage-bin/mktemp" <<EOF
#!/bin/sh
case "\$*" in (*.herdr-t4-keys.*) echo "mktemp: cannot stage \$*" >&2; exit 1 ;; esac
exec "$real_mktemp" "\$@"
EOF
cat > "$tmp/no-stage-bin/update" <<EOF
#!/bin/sh
PATH="$tmp/no-stage-bin:\$PATH" exec "$src/scripts/update.sh"
EOF
chmod +x "$tmp/no-stage-bin/mktemp" "$tmp/no-stage-bin/update"
reject_preflight "$tmp/no-stage" 'cannot stage' 'an unstageable keys.json' "$tmp/no-stage-bin/update"

# An older update's chat (herdr-chat's): its mods, its Node host's builds, its new-chat block, its templates and Pi's
# lock extension. Pi's lock extension here isn't the one it shipped, so it's someone's.
tpl="$XDG_CONFIG_HOME/herdr-core/templates"
mkdir -p "$app/mods/chat" "$app/mods/new-chat" "$app/data/herdr-t4/chat/b1-1/bin" "$HOME/.pi/agent/extensions"
touch "$app/mods/chat/main.js" "$app/mods/new-chat/main.js"
# An agent only it knew where to find (its config.json): the chat's host keeps the path.
printf '%s\n' '#!/bin/sh' > "$tmp/old-agy"
chmod +x "$tmp/old-agy"
jq -n --arg p "$tmp/old-agy" '{agy: $p}' > "$app/mods/chat/config.json"
jq '.floating += [{"id":"new-chat-commands","type":"block","size":{"px":0},"content":{"mod":"new-chat"}}]' "$layout" > "$tmp/layout.json" && cp "$tmp/layout.json" "$layout"
old_tpl=$(printf '%s\n' '---' "command: env 'HERDR_APP_HOME=$app' '$app/data/herdr-t4/chat/current/bin/herdr-chat-subagent' --provider gone" 'installed-by: herdr-chat' '---')
printf "%s\n" "$old_tpl" > "$tpl/gone-chat.md"
ext="$HOME/.pi/agent/extensions/herdr-chat-lock.ts"
echo '// mine' > "$ext"
# While one of its chats runs (its registry's pid runs its host), it all stays, and that's said.
old_running="$tmp/old-running"
cp -R "$app/." "$old_running"
mkdir -p "$old_running/data/herdr-chat/chats"
sh -c 'sleep 60; :' fake/host/main.ts &
old_host=$!
echo "{\"build\":\"b1\",\"pid\":$old_host}" > "$old_running/data/herdr-chat/chats/c-1.json"
out=$(HERDR_APP_HOME="$old_running" "$src/scripts/update.sh")
kill "$old_host"
ok test -f "$old_running/mods/chat/main.js"
ok test -d "$old_running/data/herdr-t4/chat/b1-1"
is '.["layout:herdr-t4"]["cmd-k"]' "$old_running/keys.json" mod.open:new-chat
is '[.floating[].id] | join(",")' "$old_running/layouts/herdr-t4.json" tabs-keys,t4-chat-commands,new-chat-commands
printf '%s\n' "$out" | grep -F 'the old chat stays while one of its chats is open' >/dev/null || { echo "FAIL check-update: a kept old chat wasn't said: $out"; fail=1; }
# An older update's sub-agents note: it goes the once its record says, with the separator it added, and a file it made.
note=$(printf '%s\n' '<!-- herdr-chat:subagents begin -->' '## Sub-agents in Herdr' 'old text' '<!-- herdr-chat:subagents end -->')
printf 'mine\n\n%s\n' "$note" > "$HOME/.claude/CLAUDE.md"
printf '%s\n' "$note" > "$HOME/.pi/agent/AGENTS.md"
mkdir -p "$app/data/herdr-chat"
jq -n --arg c "$HOME/.claude/CLAUDE.md" --arg p "$HOME/.pi/agent/AGENTS.md" \
  '{files: {($c): {sep: "\n", created: false}, ($p): {sep: "", created: true}}}' > "$app/data/herdr-chat/install-instructions.json"
echo '{}' > "$app/data/herdr-chat/settings.json"
out=$(update)
if [ "$(mode "$layout")" != 644 ] || [ "$(mode "$app/keys.json")" != 640 ]; then
  echo 'FAIL check-update: update changed layout or keys permissions'
  fail=1
fi
ok test ! -e "$app/mods/t4-tabs/stale.js"
ok test -f "$app/mods/t4-home/main.js"
# The checks stay in the repo, and an older update's copies go; gpui-shell's jsconfig.json stays.
ok test -z "$(find "$app/mods" -name 'check*.cjs')"
ok test -f "$app/mods/t4-tabs/jsconfig.json"
ok test -f "$app/mods/mine/main.js"
ok test -f "$app/mods/review/main.js"
ok test ! -e "$app/mods/t4-theme-export"
ok test ! -e "$app/themes/catppuccin-latte.json"
ok cmp -s "$src/extras/themes/t3-code-dark.json" "$app/themes/t3-code-dark.json"
is .open "$app/mods/pulls-review/config.json" herdr
is .theme "$layout" win98
is '[.. | objects | .focus? | objects | .color][0]' "$layout" accent
review_blocks='[.. | objects | select(.content?.mod? == "pulls-review")]'
# The ordinary Review bar keeps its count-rendering mode and block props.
is "$review_blocks" "$layout" "$(printf '%s\n' "$review" | jq -cS '[.]')"
is '[.. | objects | select(.id? == "tabs-row") | .children[].id] | join(",")' "$layout" tabs,my-review,tabs-end,window-end,tabs-end-inset
is .global.a "$app/keys.json" b
is '.["layout:herdr-t4"]["cmd-p"]' "$app/keys.json" mod.open:t4-picker
is '.["layout:herdr-t4"]["cmd-x"]' "$app/keys.json" mine
is '.["mod:t4-picker"]["cmd-w"]' "$app/keys.json" overlay.close
case "$out" in *"replaced: cmd-p = old"*) ;; *) echo "FAIL check-update: no word of the replaced key"; exit 1 ;; esac
case "$out" in *"kept, not in the repo: cmd-x = mine"*) ;; *) echo "FAIL check-update: no word of the kept key"; exit 1 ;; esac

# The old chat goes: its mods, builds and block, its keys (the person's own to it too, each said), its templates for agents
# not found now; the person's chat settings, their template and a Pi extension that isn't the one it shipped stay.
for gone in "$app/mods/chat" "$app/mods/new-chat" "$app/data/herdr-t4/chat" "$tpl/gone-chat.md"; do
  ok test ! -e "$gone"
done
ok test -f "$app/data/herdr-chat/settings.json"
ok test -f "$ext"
is '[.. | strings | select(. == "mod.open:new-chat")] | length' "$app/keys.json" 0
is 'has("mod:new-chat")' "$app/keys.json" false
printf '%s\n' "$out" | grep -F 'removed: the mod:new-chat section' >/dev/null || { echo "FAIL check-update: a removed key section wasn't said: $out"; fail=1; }
is .agy "$app/data/herdr-t4/chat-host/agents.json" "$tmp/old-agy"
is '.["layout:herdr-t4"] | [.["cmd-shift-e"], .["cmd-j"]] | join(",")' "$app/keys.json" ,t4-tabs.files
printf '%s\n' "$out" | grep -F 'removed: cmd-shift-e = t4-tabs.files in layout:herdr-t4 (Files is no longer in the space panel)' >/dev/null || { echo "FAIL check-update: Files' removed key wasn't said: $out"; fail=1; }
printf '%s\n' "$out" | grep -F 'removed: cmd-k = mod.open:new-chat in layout:herdr-t4' >/dev/null || { echo "FAIL check-update: a removed key wasn't said: $out"; fail=1; }
printf '%s\n' "$out" | grep -F "removed the old chat's $app/mods/chat" >/dev/null || { echo "FAIL check-update: the old chat's removal wasn't said: $out"; fail=1; }

# Linux takes keys.linux.json: the same commands on ctrl-alt, merged the same way.
linux="$tmp/linux-home"
cp -R "$app/." "$linux"
echo '{"global":{"a":"b"}}' > "$linux/keys.json"
HERDR_APP_HOME="$linux" HERDR_T4_PLATFORM=Linux "$src/scripts/update.sh" >/dev/null
is .global.a "$linux/keys.json" b
is '.["layout:herdr-t4"]["ctrl-alt-p"]' "$linux/keys.json" mod.open:t4-picker
is '[.[] | keys[] | select(startswith("cmd-"))] | length' "$linux/keys.json" 0

# The Review extra's review is a space panel page after the layout's own (Pull requests, Issues); no id twice.
pages='[.. | objects | select(.id? == "panel-body") | .children[].id] | join(",")'
unique='[.. | objects | .id? | strings] | length == (unique | length)'
is "$pages" "$layout" panel-empty,pulls,issues,review
is "$unique" "$layout" true

# The chat: its block, once, and sub-agents: an hc template per agent on PATH naming its host (one that isn't the chat's
# is left alone), and the old note out of the agents' instructions.
is '[.floating[].id] | join(",")' "$layout" tabs-keys,t4-chat-commands
# (Templates are the person's, one set: the last home updated is the one they name.)
ok grep -qxE "command: env 'HERDR_APP_HOME=.*' '.*/data/herdr-t4/chat-host/current/t4-chat-host' run --agent pi --program '$tmp/bin/pi' --hc '$tmp/bin/hc'" "$tpl/pi-chat.md"
ok test "$(cat "$tpl/claude-chat.md")" = mine
echo mine > "$tmp/mine"
ok cmp -s "$tmp/mine" "$HOME/.claude/CLAUDE.md"
ok test ! -e "$HOME/.pi/agent/AGENTS.md"
ok test ! -e "$app/data/herdr-chat/install-instructions.json"
printf '%s\n' "$out" | grep -F "chat: took the sub-agents note out of $HOME/.claude/CLAUDE.md" >/dev/null || { echo "FAIL check-update: the note's removal wasn't said: $out"; fail=1; }
# A note with no record (another install's) stays.
printf '\n%s\n' "$note" >> "$HOME/.claude/CLAUDE.md"
cp "$HOME/.claude/CLAUDE.md" "$tmp/claude.md"
# The host: cargo builds it once, into a build named by its source.
host_home="$app/data/herdr-t4/chat-host"
host_builds() { find "$host_home" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -exec basename {} \; | sort | tr '\n' ' '; }
built=$(host_builds)
ok test "$(readlink "$host_home/current")" = "${built% }"
ok test -x "$host_home/${built% }/t4-chat-host"
is .pi "$host_home/agents.json" "$tmp/bin/pi"
builds=$(wc -l < "$CARGO_LOG")
# Again: the same build is kept, and an older one goes unless a running chat's host uses it. The registry names running
# hosts by pid and binary (its real path, which this home's may not be); a crashed one's pid is another program's.
mkdir -p "$host_home/hold1" "$host_home/hold2" "$app/data/herdr-t4/chats"
sh -c 'sleep 60; :' t4-chat-host serve &
t4_host=$!
echo "{\"pid\":$t4_host,\"exe\":\"/real$host_home/hold2/t4-chat-host\"}" > "$app/data/herdr-t4/chats/c-live.json"
# A sub-agent's host (`run`) is one too.
mkdir -p "$host_home/hold3"
sh -c 'sleep 60; :' t4-chat-host run &
t4_sub=$!
echo "{\"pid\":$t4_sub,\"exe\":\"$host_home/hold3/t4-chat-host\"}" > "$app/data/herdr-t4/chats/c-sub.json"
echo "{\"pid\":$$,\"exe\":\"$host_home/hold1/t4-chat-host\"}" > "$app/data/herdr-t4/chats/c-crashed.json"
# An agent the shell running this doesn't find keeps the path recorded before, while that path is there.
printf '%s\n' '#!/bin/sh' > "$tmp/elsewhere-zz"
chmod +x "$tmp/elsewhere-zz"
jq --arg p "$tmp/elsewhere-zz" '.devin = $p | .agy = "/nowhere/agy"' "$host_home/agents.json" > "$tmp/agents.json" && cp "$tmp/agents.json" "$host_home/agents.json"
PATH="$tmp/bin:$(dirname "$(command -v node)"):/usr/bin:/bin" HERDR_APP_HOME="$app" "$src/scripts/update.sh" >/dev/null
is '[.devin, has("agy")]' "$host_home/agents.json" "[\"$tmp/elsewhere-zz\",false]"
ok grep -qxE "command: env 'HERDR_APP_HOME=.*' '.*/data/herdr-t4/chat-host/current/t4-chat-host' run --agent devin --program '$tmp/elsewhere-zz' --hc '$tmp/bin/hc'" "$tpl/devin-chat.md"
ok test "$(host_builds)" = "$built""hold2 hold3 "
ok test "$(readlink "$host_home/current")" = "${built% }"
ok test "$(wc -l < "$CARGO_LOG")" -eq "$builds"
android_home="$app/data/herdr-t4/android-host"
android_builds() { find "$android_home" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -exec basename {} \; | sort | tr '\n' ' '; }
built_android=$(android_builds)
ok test "$(readlink "$android_home/current")" = "${built_android% }"
ok test -x "$android_home/${built_android% }/t4-android-host"
for n in 1001 1002; do mkdir -p "$android_home/$n"; printf '#!/bin/sh\n' > "$android_home/$n/t4-android-host"; chmod +x "$android_home/$n/t4-android-host"; done
sh -c 'sleep 60; :' "$android_home/1002/t4-android-host" &
android_host=$!
android_build_count=$(wc -l < "$CARGO_LOG")
out=$(update)
ok test ! -e "$android_home/1001"
ok test -x "$android_home/1002/t4-android-host"
ok test "$(readlink "$android_home/current")" = "${built_android% }"
ok test "$(wc -l < "$CARGO_LOG")" -eq "$android_build_count"
kill "$android_host"; wait "$android_host" 2>/dev/null || :
for n in 1003 1004; do mkdir -p "$android_home/$n"; printf '#!/bin/sh\n' > "$android_home/$n/t4-android-host"; chmod +x "$android_home/$n/t4-android-host"; done
printf 'fail\n' > "$tmp/ps-mode"
update >/dev/null
ok test -d "$android_home/1003"
printf 'current\n' > "$tmp/ps-mode"
update >/dev/null
ok test -d "$android_home/1004"
rm -f "$tmp/ps-mode"
update >/dev/null
ok test ! -e "$android_home/1003"
ok test ! -e "$android_home/1004"
is '[.floating[].id] | join(",")' "$layout" tabs-keys,t4-chat-commands
ok cmp -s "$tmp/claude.md" "$HOME/.claude/CLAUDE.md"

# A template it can't write (read-only, a dotfiles manager's) is said, and the rest still installs.
chmod 444 "$tpl/pi-chat.md"
out=$(update) || { echo "FAIL check-update: a read-only template stopped the update"; fail=1; }
chmod 644 "$tpl/pi-chat.md"
printf '%s\n' "$out" | grep -F "couldn't write $tpl/pi-chat.md" >/dev/null || { echo "FAIL check-update: a read-only template wasn't reported: $out"; fail=1; }

# --without-chat: refused while a chat's host runs, changing nothing.
before=$(mktemp -d "$tmp/before.XXXXXX")
cp -R "$app/." "$before"
if HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat 2>/dev/null; then echo "FAIL check-update: a running chat didn't stop --without-chat"; fail=1; fi
diff -qr "$before" "$app" >/dev/null || { echo "FAIL check-update: the install changed despite a running chat"; fail=1; }
kill "$t4_host"; wait "$t4_host" 2>/dev/null || :
# And a sub-agent's.
if HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat 2>/dev/null; then echo "FAIL check-update: a running sub-agent didn't stop --without-chat"; fail=1; fi
kill "$t4_sub"
# Then all an install put in goes; their template, a template another home installed and settings stay.
sed "s|HERDR_APP_HOME=$app'|HERDR_APP_HOME=/other'|" "$tpl/pi-chat.md" > "$tpl/codex-chat.md"
HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat >/dev/null
for gone in "$host_home" "$tpl/pi-chat.md" "$tpl/devin-chat.md"; do
  ok test ! -e "$gone"
done
ok test -f "$tpl/codex-chat.md"
rm "$tpl/codex-chat.md"
ok test "$(cat "$tpl/claude-chat.md")" = mine
ok test -f "$app/data/herdr-chat/settings.json"
is '[.floating[].id] | join(",")' "$layout" tabs-keys
# It stays out, and says so, until --with-chat brings it back; a crashed chat's pid, now another program's, doesn't stop it.
out=$(update)
ok test ! -e "$host_home"
printf '%s\n' "$out" | grep -F 'chat: off; update.sh --with-chat brings it back' >/dev/null || { echo "FAIL check-update: an off chat wasn't reported: $out"; fail=1; }
HERDR_APP_HOME="$app" "$src/scripts/update.sh" --with-chat >/dev/null
ok test -x "$host_home/current/t4-chat-host"
is '[.floating[].id] | join(",")' "$layout" tabs-keys,t4-chat-commands

# A host that can't be built says why: the one installed before stays with its block, and a home with none gets no block.
no_cargo="$tmp/no-cargo"
mkdir -p "$no_cargo/bin"
printf '%s\n' '#!/bin/sh' 'exit 1' > "$no_cargo/bin/cargo"
chmod +x "$no_cargo/bin/cargo"
cp -R "$app/." "$no_cargo/home"
cp -R "$app/." "$no_cargo/kept"
# An older source's build, installed before.
kept_host="$no_cargo/kept/data/herdr-t4/chat-host"
mv "$kept_host/$(readlink "$kept_host/current")" "$kept_host/older"
ln -sfn older "$kept_host/current"
out=$(XDG_CACHE_HOME="$no_cargo/cache" PATH="$no_cargo/bin:$PATH" HERDR_APP_HOME="$no_cargo/kept" "$src/scripts/update.sh" 2>/dev/null)
is '[.floating[].id] | join(",")' "$no_cargo/kept/layouts/herdr-t4.json" tabs-keys,t4-chat-commands
ok test "$(readlink "$kept_host/current")" = older
printf '%s\n' "$out" | grep -F 'cargo build failed (above), the one installed before stays' >/dev/null || { echo "FAIL check-update: a failed build wasn't reported: $out"; fail=1; }
rm -rf "$no_cargo/home/data/herdr-t4"
out=$(XDG_CACHE_HOME="$no_cargo/cache" PATH="$no_cargo/bin:$PATH" HERDR_APP_HOME="$no_cargo/home" "$src/scripts/update.sh" 2>/dev/null)
is '[.floating[].id] | join(",")' "$no_cargo/home/layouts/herdr-t4.json" tabs-keys
no_android="$tmp/no-android"
cp -R "$app/." "$no_android"
rm -rf "$no_android/data/herdr-t4/android-host"
out=$(XDG_CACHE_HOME="$no_cargo/cache" PATH="$no_cargo/bin:$PATH" HERDR_APP_HOME="$no_android" "$src/scripts/update.sh" 2>/dev/null)
ok test ! -e "$no_android/data/herdr-t4/android-host"
printf '%s\n' "$out" | grep -F "android host: cargo build failed (above), and no build was installed before" >/dev/null || { echo "FAIL check-update: a missing Android host build wasn't reported: $out"; fail=1; }
mkdir -p "$no_android/data/herdr-t4/android-host/older"
printf '#!/bin/sh\n' > "$no_android/data/herdr-t4/android-host/older/t4-android-host"
chmod +x "$no_android/data/herdr-t4/android-host/older/t4-android-host"
ln -sfn older "$no_android/data/herdr-t4/android-host/current"
out=$(XDG_CACHE_HOME="$no_cargo/cache" PATH="$no_cargo/bin:$PATH" HERDR_APP_HOME="$no_android" "$src/scripts/update.sh" 2>/dev/null)
ok test "$(readlink "$no_android/data/herdr-t4/android-host/current")" = older
printf '%s\n' "$out" | grep -F "android host: cargo build failed (above), the one installed before stays" >/dev/null || { echo "FAIL check-update: a kept Android host build wasn't reported: $out"; fail=1; }
rm -rf "$no_android/data/herdr-t4/android-host"
# Pi's lock extension the old chat shipped goes with it (from git: this checkout no longer has it).
if shipped=$(git -C "$src" show a2801e8:chat/extension/herdr-chat-lock.ts 2>/dev/null); then
  shipped_home="$tmp/shipped"
  cp -R "$app/." "$shipped_home"
  mkdir -p "$shipped_home/mods/chat"
  cp "$ext" "$tmp/ext-mine"
  printf '%s\n' "$shipped" > "$ext"
  HERDR_APP_HOME="$shipped_home" "$src/scripts/update.sh" >/dev/null
  ok test ! -e "$ext"
  cp "$tmp/ext-mine" "$ext"
fi
# herdr-chat's own install (its mods marked .herdr-chat) is left as it is: its block, its templates (marked as ours but
# naming no home). Its note stays, with the record it keeps where the layout's older updates kept theirs.
theirs="$tmp/theirs"
cp -R "$app/." "$theirs"
mkdir -p "$theirs/mods/chat" "$theirs/mods/new-chat"
touch "$theirs/mods/chat/.herdr-chat" "$theirs/mods/new-chat/main.js"
jq '.floating += [{"id":"new-chat-commands","type":"block","size":{"px":0},"content":{"mod":"new-chat"}}]' "$theirs/layouts/herdr-t4.json" > "$tmp/layout.json" && cp "$tmp/layout.json" "$theirs/layouts/herdr-t4.json"
their_tpl=$(printf '%s\n' '---' "command: '/their/herdr-chat-subagent' --provider pi" 'installed-by: herdr-chat' '---')
printf '%s\n' "$their_tpl" > "$tpl/pi-chat.md"
mkdir -p "$HOME/.codex" && printf '%s\n' "$note" > "$HOME/.codex/AGENTS.md"
echo '{"files":{}}' > "$theirs/data/herdr-chat/install-instructions.json"
HERDR_APP_HOME="$theirs" "$src/scripts/update.sh" >/dev/null
ok test -f "$theirs/data/herdr-chat/install-instructions.json"
ok grep -qF '## Sub-agents in Herdr' "$HOME/.codex/AGENTS.md"
rm "$HOME/.codex/AGENTS.md"
ok test -f "$theirs/mods/chat/.herdr-chat"
ok test -f "$theirs/mods/new-chat/main.js"
ok test "$(cat "$tpl/pi-chat.md")" = "$their_tpl"
is '[.floating[].id] | join(",")' "$theirs/layouts/herdr-t4.json" tabs-keys,t4-chat-commands,new-chat-commands

# rsync --delete would remove the installed entry, so the copied source must have one too.
bad_src="$tmp/bad-source"
bad_src_home="$tmp/bad-source-home"
mkdir -p "$bad_src/scripts" "$bad_src_home"
cp "$src/scripts/update.sh" "$bad_src/scripts/"
cp -R "$src/layouts" "$src/mods" "$src/extras" "$bad_src/"
for pkg in chat-host android-host; do
  mkdir -p "$bad_src/packages/$pkg"
  cp -R "$src/packages/$pkg/Cargo.toml" "$src/packages/$pkg/Cargo.lock" "$src/packages/$pkg/src" "$bad_src/packages/$pkg/"
done
cp "$src/keys.json" "$bad_src/"
cp -R "$app/." "$bad_src_home"
rm "$bad_src/mods/t4-tabs/main.js"
reject_preflight "$bad_src_home" t4-tabs 'missing t4-tabs entry in the copied source' "$bad_src/scripts/update.sh"

# Run with a legacy toggle block instead: it keeps its own props, independently of the count bar.
legacy=$(printf '%s\n' "$review" | jq -c '.content.props.toggle = true')
export_block='{"id":"theme-export","type":"block","size":{"px":0},"content":{"mod":"t4-theme-export"}}'
mkdir "$app/mods/t4-theme-export"
jq --argjson legacy "$legacy" --argjson export "$export_block" '
    (.. | objects | select(.id? == "my-review")) = $legacy
  | (.. | objects | select(.id? == "work") | .children) += [$export]
  | (.. | objects | select(.id? == "panel-body") | .active) = "review"
' "$layout" > "$tmp/layout.json"
mv "$tmp/layout.json" "$layout"
update >/dev/null
is "$review_blocks" "$layout" "$(printf '%s\n' "$legacy" | jq -cS '[.]')"
is '(.. | objects | select(.content?.mod? == "t4-theme-export"))' "$layout" "$(printf '%s\n' "$export_block" | jq -cS .)"
is '(.. | objects | select(.id? == "panel-body") | .active)' "$layout" review
is "$pages" "$layout" panel-empty,pulls,issues,review
is "$unique" "$layout" true

# Uninstall the extras while the layout still names them, including the Review bar in the tab row.
rm -rf "$app/mods/pulls-review" "$app/mods/review" "$app/mods/t4-theme-export"
update >/dev/null
is '[.. | objects | .mod? | strings | select(. == "pulls-review" or . == "review" or . == "t4-theme-export")]' "$layout" '[]'
is "$pages" "$layout" panel-empty,pulls,issues
is '(.. | objects | select(.id? == "panel-body") | .active)' "$layout" panel-empty
ok test ! -e "$app/mods/pulls-review"
ok test ! -e "$app/mods/review"
ok test ! -e "$app/mods/t4-theme-export"

# Herdr checks nested mod references too. This one is only in the carried-over block.
mkdir "$app/mods/pulls-review"
touch "$app/mods/pulls-review/main.js"
touch "$app/mods/t4-tabs/stale.js"
jq --argjson review "$review" '
  (.. | objects | select(.id? == "tabs-row") | .children) += [$review | .content.props.popover.mod = "absent-popover"]
' "$layout" > "$tmp/layout.json"
mv "$tmp/layout.json" "$layout"
reject_preflight "$app" absent-popover 'missing nested popover'

# Pause the first update at its first copy while testing a competing one and an independent home.
held="$tmp/overlap-home"
other="$tmp/other-home"
mkdir -p "$held/mods/workspace-status" "$other/mods/workspace-status" "$tmp/bin"
touch "$held/mods/workspace-status/main.js" "$other/mods/workspace-status/main.js"
mkdir "$held/layouts"
cp "$src/layouts/herdr-t4.json" "$held/layouts/"
echo '{}' > "$held/keys.json"
echo '{}' > "$other/keys.json"
CHECK_UPDATE_REAL_RSYNC=$(command -v rsync)
CHECK_UPDATE_REAL_MV=$(command -v mv)
CHECK_UPDATE_GATE=$tmp
export CHECK_UPDATE_REAL_RSYNC CHECK_UPDATE_REAL_MV CHECK_UPDATE_GATE
cat > "$tmp/bin/rsync" <<'EOF'
#!/bin/sh
set -eu
gate=$CHECK_UPDATE_GATE
if [ "${CHECK_UPDATE_ROLE:-}" = hold ] && [ ! -e "$gate/held" ]; then
  touch "$gate/held"
  echo ready > "$gate/ready"
  read -r _ < "$gate/release"
fi
if [ "${CHECK_UPDATE_ROLE:-}" = compete ]; then touch "$gate/competed"; fi
exec "$CHECK_UPDATE_REAL_RSYNC" "$@"
EOF
cat > "$tmp/bin/mv" <<'EOF'
#!/bin/sh
set -eu
"$CHECK_UPDATE_REAL_MV" "$@"
case "${CHECK_UPDATE_ROLE:-}:$2" in
  (late:*/layouts/herdr-t4.json) cp "$CHECK_UPDATE_GATE/saved-keys.json" "$HERDR_APP_HOME/keys.json" ;;
esac
EOF
chmod +x "$tmp/bin/rsync" "$tmp/bin/mv"
# The held update and this check wake each other through two FIFOs, never by looking again after a while. Both stay open
# both ways here: neither side waits for the other to open one, and a line written is kept until it is read.
hold_update() {
  rm -f "$tmp/ready" "$tmp/release" "$tmp/held"
  mkfifo "$tmp/ready" "$tmp/release"
  exec 7<>"$tmp/ready" 8<>"$tmp/release"
  (
    code=0
    PATH="$tmp/bin:$PATH" CHECK_UPDATE_ROLE=hold HERDR_APP_HOME="$held" "$src/scripts/update.sh" > "$tmp/held.out" 2>&1 || code=$?
    echo ended > "$tmp/ready"
    exit "$code"
  ) &
  worker=$!
  read -r reached <&7
  if [ "$reached" != ready ]; then
    cat "$tmp/held.out"
    echo "FAIL check-update: update never reached its first copy"
    exit 1
  fi
}
release() { echo go >&8 || :; } 2>/dev/null
expect_conflict() {
  release
  if wait "$worker"; then
    echo "FAIL check-update: update succeeded despite a concurrent save to $1"
    fail=1
  else
    if ! grep -F "$1" "$tmp/held.out" >/dev/null || ! grep -F 'already updated' "$tmp/held.out" >/dev/null ||
      ! grep -F "$3" "$tmp/held.out" >/dev/null; then
      echo "FAIL check-update: conflict with $1 did not name the file and report partial updates"
      cat "$tmp/held.out"
      fail=1
    fi
  fi
  worker=
  if ! cmp -s "$2" "$held/$1"; then
    echo "FAIL check-update: update overwrote a concurrent save to $1"
    fail=1
  fi
}
hold_update
if out=$(PATH="$tmp/bin:$PATH" CHECK_UPDATE_ROLE=compete HERDR_APP_HOME="$held/." "$src/scripts/update.sh" 2>&1); then
  echo "FAIL check-update: a concurrent update to the same home succeeded"
  fail=1
elif ! printf '%s\n' "$out" | grep -F 'update already active' >/dev/null; then
  echo "FAIL check-update: concurrent update failed without reporting the lock: $out"
  fail=1
fi
if [ -e "$tmp/competed" ]; then
  echo "FAIL check-update: a concurrent update reached rsync for the same home"
  fail=1
fi
HERDR_APP_HOME="$other" "$src/scripts/update.sh" >/dev/null
ok test -f "$other/layouts/herdr-t4.json"
is '.["layout:herdr-t4"]["cmd-p"]' "$other/keys.json" mod.open:t4-picker

# A save stops it, even with t4-chrome's own write (below) riding along.
jq '.theme = "win98" | (.. | objects | .focus? | objects | .color) = "accent" | .traffic_lights[1] = 14' "$held/layouts/herdr-t4.json" > "$tmp/saved-layout.json"
cp "$tmp/saved-layout.json" "$held/layouts/herdr-t4.json"
expect_conflict layouts/herdr-t4.json "$tmp/saved-layout.json" 'Layout and keys were not replaced.'
ok test -f "$held/mods/t4-home/main.js"
is 'length' "$held/keys.json" 0

hold_update
echo '{"global":{"new":"binding"}}' > "$tmp/saved-keys.json"
cp "$tmp/saved-keys.json" "$held/keys.json"
expect_conflict keys.json "$tmp/saved-keys.json" 'Layout and keys were not replaced.'
ok cmp -s "$tmp/saved-layout.json" "$held/layouts/herdr-t4.json"

# A save after the layout rename still wins, and the error names the already-published layout.
echo '{"global":{"new":"late binding"}}' > "$tmp/saved-keys.json"
PATH="$tmp/bin:$PATH" CHECK_UPDATE_ROLE=late HERDR_APP_HOME="$held" "$src/scripts/update.sh" > "$tmp/held.out" 2>&1 &
worker=$!
expect_conflict keys.json "$tmp/saved-keys.json" 'The layout JSON was also updated. Keys were not replaced.'

# The next run takes fresh snapshots and retains both saves while updating normally.
HERDR_APP_HOME="$held" "$src/scripts/update.sh" >/dev/null
is .theme "$held/layouts/herdr-t4.json" win98
is '[.. | objects | .focus? | objects | .color][0]' "$held/layouts/herdr-t4.json" accent
is .global.new "$held/keys.json" 'late binding'
is '.["layout:herdr-t4"]["cmd-p"]' "$held/keys.json" mod.open:t4-picker

# t4-chrome fits the window buttons and the sidebar's minimum to the brand row itself, as soon as its new copy loads:
# its write, reformatted here, isn't the person's save. The update goes on and the repo's values go in, which it fits again.
hold_update
jq '.traffic_lights[1] = 14 | (.. | objects | select(.id? == "sidebar")) .min = 239' "$held/layouts/herdr-t4.json" > "$tmp/aligned.json"
cp "$tmp/aligned.json" "$held/layouts/herdr-t4.json"
release
if ! wait "$worker"; then
  echo "FAIL check-update: t4-chrome's own layout write stopped the update"
  cat "$tmp/held.out"
  fail=1
fi
worker=
is '.traffic_lights' "$held/layouts/herdr-t4.json" "$(jq -c .traffic_lights "$src/layouts/herdr-t4.json")"
is '[.. | objects | select(.id? == "sidebar") | .min][0]' "$held/layouts/herdr-t4.json" 208
is .theme "$held/layouts/herdr-t4.json" win98

# A save that stops --without-chat (here once the layout is swapped, before the chat goes) keeps the choice: the plain run
# it asks for takes the chat out.
conflict="$tmp/conflict"
mkdir -p "$conflict/mods/workspace-status"
touch "$conflict/mods/workspace-status/main.js"
echo '{}' > "$conflict/keys.json"
HERDR_APP_HOME="$conflict" "$src/scripts/update.sh" >/dev/null
echo '{"global":{"mine":"binding"}}' > "$tmp/saved-keys.json"
if PATH="$tmp/bin:$PATH" CHECK_UPDATE_ROLE=late HERDR_APP_HOME="$conflict" "$src/scripts/update.sh" --without-chat >/dev/null 2>&1; then
  echo "FAIL check-update: a save didn't stop --without-chat"
  fail=1
fi
ok test -x "$conflict/data/herdr-t4/chat-host/current/t4-chat-host"
HERDR_APP_HOME="$conflict" "$src/scripts/update.sh" >/dev/null
ok test ! -e "$conflict/data/herdr-t4/chat-host"
is .global.mine "$conflict/keys.json" binding
exit "$fail"
