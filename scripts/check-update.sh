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
# The chat's install needs hc, and npm for its host's packages: stand-ins, so it runs offline. Node is the real one.
mkdir "$tmp/bin"
printf '%s\n' '#!/bin/sh' 'echo "$PWD" >> "$NPM_LOG"; mkdir -p node_modules/ws' > "$tmp/bin/npm"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$tmp/bin/hc"
printf '%s\n' '#!/bin/sh' > "$tmp/bin/pi"
cp "$tmp/bin/pi" "$tmp/bin/claude"
chmod +x "$tmp/bin/npm" "$tmp/bin/hc" "$tmp/bin/pi" "$tmp/bin/claude"
# cargo builds the new chat's host: a stand-in that puts a binary where --target-dir says, and logs each build.
cat > "$tmp/bin/cargo" <<'CARGO'
#!/bin/sh
while [ $# -gt 0 ]; do [ "$1" != --target-dir ] || t=$2; shift; done
mkdir -p "$t/release" && printf '#!/bin/sh\n' > "$t/release/t4-chat-host" && chmod +x "$t/release/t4-chat-host" && echo build >> "$CARGO_LOG"
CARGO
chmod +x "$tmp/bin/cargo"
# It also writes into the agents' own folders (~/.claude, ~/.pi/agent) and herdr-core's templates: a throwaway home here.
# The node itself goes on PATH before HOME moves, since a version manager's shim reads HOME.
export PATH="$tmp/bin:$(dirname "$(node -p process.execPath)"):$PATH" NPM_LOG="$tmp/npm.log" CARGO_LOG="$tmp/cargo.log"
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
echo '{"global":{"a":"b"},"layout:herdr-t4":{"cmd-p":"old","cmd-x":"mine","cmd-i":"mod.open:new-chat","cmd-k":"mod.open:new-chat"}}' > "$app/keys.json"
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

# The chat's packages come from an installed build with the same lock, here this checkout's (check.sh installs them).
mkdir -p "$app/data/herdr-t4/chat/donor"
cp "$src/chat/package-lock.json" "$app/data/herdr-t4/chat/donor/"
cp -R "$src/chat/node_modules" "$app/data/herdr-t4/chat/donor/"
: > "$NPM_LOG"
# An older update's sub-agents note: it goes the once its record says, with the separator it added, and a file it made.
note=$(printf '%s\n' '<!-- herdr-chat:subagents begin -->' '## Sub-agents in Herdr' 'old text' '<!-- herdr-chat:subagents end -->')
printf 'mine\n\n%s\n' "$note" > "$HOME/.claude/CLAUDE.md"
printf '%s\n' "$note" > "$HOME/.pi/agent/AGENTS.md"
mkdir -p "$app/data/herdr-chat"
jq -n --arg c "$HOME/.claude/CLAUDE.md" --arg p "$HOME/.pi/agent/AGENTS.md" \
  '{files: {($c): {sep: "\n", created: false}, ($p): {sep: "", created: true}}}' > "$app/data/herdr-chat/install-instructions.json"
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
# New chat's old key goes, and says so; the person's own binding to it stays.
is '.["layout:herdr-t4"] | [has("cmd-i"), .["cmd-k"]]' "$app/keys.json" '[false,"mod.open:new-chat"]'
case "$out" in *"removed: cmd-i = mod.open:new-chat in layout:herdr-t4"*) ;; *) echo "FAIL check-update: no word of the removed key"; exit 1 ;; esac

# Linux takes keys.linux.json: the same commands on ctrl-alt, merged the same way.
linux="$tmp/linux-home"
cp -R "$app/." "$linux"
echo '{"global":{"a":"b"}}' > "$linux/keys.json"
HERDR_APP_HOME="$linux" HERDR_T4_PLATFORM=Linux "$src/scripts/update.sh" >/dev/null
is .global.a "$linux/keys.json" b
is '.["layout:herdr-t4"]["ctrl-alt-p"]' "$linux/keys.json" mod.open:t4-picker
is '[.[] | keys[] | select(startswith("cmd-"))] | length' "$linux/keys.json" 0

# The Review extra's review is a space panel page after the layout's own (Files, Pull requests, Issues); no id twice.
pages='[.. | objects | select(.id? == "panel-body") | .children[].id] | join(",")'
unique='[.. | objects | .id? | strings] | length == (unique | length)'
is "$pages" "$layout" files,panel-empty,pulls,issues,review
is "$unique" "$layout" true

# The chat: its mods, its host as a build under data/herdr-t4/chat, a config.json naming it, and the new-chat block, once.
cfg="$app/mods/chat/config.json"
host=$(jq -r .host "$cfg")
ok test -f "$app/mods/chat/main.js"
ok test -f "$app/mods/new-chat/main.js"
ok test ! -s "$NPM_LOG"
ok test ! -e "$app/data/herdr-t4/chat/donor"
ok test "$("$host" build | jq -r .build)" = "$(jq -r .build "$cfg")"
is '[.host, .node, .hc, .build] | map(type) | unique' "$cfg" '["string"]'
is '[.floating[].id] | join(",")' "$layout" tabs-keys,new-chat-commands,t4-chat-commands
# Sub-agents: an hc template per agent on PATH naming the new chat's host (one that isn't the chat's is left alone), the
# old note out of the agents' instructions, and Pi's lock extension.
tpl="$XDG_CONFIG_HOME/herdr-core/templates"
# (Templates are the person's, one set: the last home updated is the one they name.)
ok grep -qxE "command: env 'HERDR_APP_HOME=.*' '.*/data/herdr-t4/chat-host/current/t4-chat-host' run --agent pi --program '$tmp/bin/pi' --hc '$tmp/bin/hc'" "$tpl/pi-chat.md"
ok test "$(cat "$tpl/claude-chat.md")" = mine
ok test "$(readlink "$app/data/herdr-t4/chat/current")" = "$(basename "$(dirname "$(dirname "$host")")")"
ok cmp -s "$src/chat/extension/herdr-chat-lock.ts" "$HOME/.pi/agent/extensions/herdr-chat-lock.ts"
echo mine > "$tmp/mine"
ok cmp -s "$tmp/mine" "$HOME/.claude/CLAUDE.md"
ok test ! -e "$HOME/.pi/agent/AGENTS.md"
ok test ! -e "$app/data/herdr-chat/install-instructions.json"
printf '%s\n' "$out" | grep -F "chat: took the sub-agents note out of $HOME/.claude/CLAUDE.md" >/dev/null || { echo "FAIL check-update: the note's removal wasn't said: $out"; fail=1; }
# A note with no record (another install's) stays.
printf '\n%s\n' "$note" >> "$HOME/.claude/CLAUDE.md"
cp "$HOME/.claude/CLAUDE.md" "$tmp/claude.md"
# The new chat's host: cargo builds it once, into a build named by its source.
host_home="$app/data/herdr-t4/chat-host"
host_builds() { find "$host_home" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -exec basename {} \; | sort | tr '\n' ' '; }
built=$(host_builds)
ok test "$(readlink "$host_home/current")" = "${built% }"
ok test -x "$host_home/${built% }/t4-chat-host"
is .pi "$host_home/agents.json" "$tmp/bin/pi"
builds=$(wc -l < "$CARGO_LOG")
# Again: the same build is kept, and an older one goes unless a running chat's host uses it.
mkdir -p "$app/data/herdr-t4/chat/old1-1" "$app/data/herdr-t4/chat/old2-1" "$app/data/herdr-chat/chats"
echo "{\"build\":\"old2\",\"pid\":$$}" > "$app/data/herdr-chat/chats/c-live.json"
# The same for the new chat's host, whose running hosts the registry names by pid and binary (its real path, which
# this home's may not be); a crashed one's pid is another program's.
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
jq --arg p "$tmp/elsewhere-zz" '.devin = $p | .agy = "/nowhere/agy"' "$cfg" > "$tmp/cfg.json" && cp "$tmp/cfg.json" "$cfg"
PATH="$tmp/bin:$(dirname "$(command -v node)"):/usr/bin:/bin" HERDR_APP_HOME="$app" "$src/scripts/update.sh" >/dev/null
is .devin "$cfg" "$tmp/elsewhere-zz"
is '[.devin, has("agy")]' "$host_home/agents.json" "[\"$tmp/elsewhere-zz\",false]"
ok grep -qxE "command: env 'HERDR_APP_HOME=.*' '.*/data/herdr-t4/chat-host/current/t4-chat-host' run --agent devin --program '$tmp/elsewhere-zz' --hc '$tmp/bin/hc'" "$tpl/devin-chat.md"
is 'has("agy")' "$cfg" false
ok test "$(jq -r .host "$cfg")" = "$host"
ok test ! -e "$app/data/herdr-t4/chat/old1-1"
ok test -d "$app/data/herdr-t4/chat/old2-1"
ok test "$(host_builds)" = "$built""hold2 hold3 "
ok test "$(readlink "$host_home/current")" = "${built% }"
ok test "$(wc -l < "$CARGO_LOG")" -eq "$builds"
is '[.floating[].id] | join(",")' "$layout" tabs-keys,new-chat-commands,t4-chat-commands
ok cmp -s "$tmp/claude.md" "$HOME/.claude/CLAUDE.md"
ok test -d "$app/data/herdr-t4/chat/current/host"

# A template it can't write (read-only, a dotfiles manager's) is said, and the rest still installs.
chmod 444 "$tpl/pi-chat.md"
out=$(update) || { echo "FAIL check-update: a read-only template stopped the update"; fail=1; }
chmod 644 "$tpl/pi-chat.md"
printf '%s\n' "$out" | grep -F "couldn't write $tpl/pi-chat.md" >/dev/null || { echo "FAIL check-update: a read-only template wasn't reported: $out"; fail=1; }

# --without-chat: refused while a chat's host runs, changing nothing (c-live above names this shell, which isn't one).
sh -c 'sleep 60; :' fake/host/main.ts &
fake_host=$!
echo "{\"build\":\"old2\",\"pid\":$fake_host}" > "$app/data/herdr-chat/chats/c-host.json"
before=$(mktemp -d "$tmp/before.XXXXXX")
cp -R "$app/." "$before"
if HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat 2>/dev/null; then echo "FAIL check-update: a running chat didn't stop --without-chat"; fail=1; fi
diff -qr "$before" "$app" >/dev/null || { echo "FAIL check-update: the install changed despite a running chat"; fail=1; }
kill "$fake_host"
# The new chat's running host stops it too.
if HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat 2>/dev/null; then echo "FAIL check-update: a running new chat didn't stop --without-chat"; fail=1; fi
diff -qr "$before" "$app" >/dev/null || { echo "FAIL check-update: the install changed despite a running new chat"; fail=1; }
kill "$t4_host"; wait "$t4_host" 2>/dev/null || :
# And a sub-agent's.
if HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat 2>/dev/null; then echo "FAIL check-update: a running sub-agent didn't stop --without-chat"; fail=1; fi
kill "$t4_sub"
# Then all an install put in goes, keys too (the person's own to new-chat as well, each said); their template, a template
# another home installed, a Pi extension that isn't this version's, and settings stay.
sed "s|HERDR_APP_HOME=$app'|HERDR_APP_HOME=/other'|" "$tpl/pi-chat.md" > "$tpl/codex-chat.md"
ext="$HOME/.pi/agent/extensions/herdr-chat-lock.ts"
echo '// mine' >> "$ext"
echo '{}' > "$app/data/herdr-chat/settings.json"
echo '{"files":{}}' > "$app/data/herdr-chat/install-instructions.json"
jq '.["layout:herdr-t4"]["cmd-j"] = "mod.open:new-chat"' "$app/keys.json" > "$tmp/keys.json" && cp "$tmp/keys.json" "$app/keys.json"
out=$(HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat)
for gone in "$app/mods/chat" "$app/mods/new-chat" "$app/data/herdr-t4/chat" "$host_home" "$tpl/pi-chat.md" "$app/data/herdr-chat/install-instructions.json"; do
  ok test ! -e "$gone"
done
ok test -f "$tpl/codex-chat.md"
ok test -f "$ext"
printf '%s\n' "$out" | grep -F "kept $ext" >/dev/null || { echo "FAIL check-update: a kept Pi extension wasn't said: $out"; fail=1; }
printf '%s\n' "$out" | grep -F 'removed: cmd-j = mod.open:new-chat in layout:herdr-t4' >/dev/null || { echo "FAIL check-update: a removed key wasn't said: $out"; fail=1; }
rm "$tpl/codex-chat.md" "$ext"
HERDR_APP_HOME="$app" "$src/scripts/update.sh" --without-chat >/dev/null
ok test "$(cat "$tpl/claude-chat.md")" = mine
ok test -f "$app/data/herdr-chat/settings.json"
is '[.floating[].id] | join(",")' "$layout" tabs-keys
is '[.. | strings | select(. == "mod.open:new-chat")] | length' "$app/keys.json" 0
is 'has("mod:new-chat")' "$app/keys.json" false
# It stays out, and says so, until --with-chat brings it back; a crashed chat's pid, now another program's, doesn't stop it.
echo "{\"build\":\"old2\",\"pid\":$$}" > "$app/data/herdr-chat/chats/c-crashed.json"
out=$(update)
ok test ! -e "$app/mods/new-chat"
printf '%s\n' "$out" | grep -F 'chat: off; update.sh --with-chat brings it back' >/dev/null || { echo "FAIL check-update: an off chat wasn't reported: $out"; fail=1; }
HERDR_APP_HOME="$app" "$src/scripts/update.sh" --with-chat >/dev/null
ok test -f "$app/mods/new-chat/main.js"
is '[.floating[].id] | join(",")' "$layout" tabs-keys,new-chat-commands,t4-chat-commands
out=$(update)
ok test -f "$app/mods/new-chat/main.js"

# A chat that can't be installed says why: without Node 24 the one installed before stays, and a home with none gets
# no new-chat block; npm failing is the same, and the layout still installs.
old_node="$tmp/old-node"
mkdir -p "$old_node/bin"
printf '%s\n' '#!/bin/sh' 'exit 1' > "$old_node/bin/node"
chmod +x "$old_node/bin/node"
cp -R "$app/." "$old_node/home"
out=$(PATH="$old_node/bin:$PATH" HERDR_APP_HOME="$old_node/home" "$src/scripts/update.sh")
is '[.floating[].id] | join(",")' "$old_node/home/layouts/herdr-t4.json" tabs-keys,new-chat-commands,t4-chat-commands
printf '%s\n' "$out" | grep -F 'kept at its installed version, it needs Node 24' >/dev/null || { echo "FAIL check-update: a kept chat wasn't reported: $out"; fail=1; }
no_npm="$tmp/no-npm"
mkdir -p "$no_npm/bin"
printf '%s\n' '#!/bin/sh' 'exit 1' > "$no_npm/bin/npm"
chmod +x "$no_npm/bin/npm"
cp -R "$app/." "$no_npm/home"
rm -rf "$no_npm/home/mods/chat" "$no_npm/home/mods/new-chat" "$no_npm/home/data/herdr-t4"
ok test ! -e "$no_npm/home/data/herdr-t4"
out=$(PATH="$no_npm/bin:$PATH" HERDR_APP_HOME="$no_npm/home" "$src/scripts/update.sh" 2>/dev/null)
ok test ! -e "$no_npm/home/mods/new-chat"
is '[.floating[].id] | join(",")' "$no_npm/home/layouts/herdr-t4.json" tabs-keys,t4-chat-commands
printf '%s\n' "$out" | grep -F 'not installed, npm ci failed' >/dev/null || { echo "FAIL check-update: npm failing wasn't reported: $out"; fail=1; }
# herdr-chat's own install (its mods marked .herdr-chat) is left as it is, with the block its new-chat answers.
# Its note stays, with the record it keeps where the layout's older updates kept theirs.
theirs="$tmp/theirs"
cp -R "$app/." "$theirs"
rm -rf "$theirs/mods/chat" "$theirs/mods/new-chat"
mkdir -p "$theirs/mods/chat" "$theirs/mods/new-chat"
touch "$theirs/mods/chat/.herdr-chat" "$theirs/mods/new-chat/main.js"
mkdir -p "$HOME/.codex" && printf '%s\n' "$note" > "$HOME/.codex/AGENTS.md"
echo '{"files":{}}' > "$theirs/data/herdr-chat/install-instructions.json"
out=$(HERDR_APP_HOME="$theirs" "$src/scripts/update.sh")
ok test -f "$theirs/data/herdr-chat/install-instructions.json"
ok grep -qF '## Sub-agents in Herdr' "$HOME/.codex/AGENTS.md"
rm "$HOME/.codex/AGENTS.md"
ok test ! -e "$theirs/mods/chat/main.js"
ok test ! -s "$theirs/mods/new-chat/main.js"
is '[.floating[].id] | join(",")' "$theirs/layouts/herdr-t4.json" tabs-keys,new-chat-commands,t4-chat-commands
printf '%s\n' "$out" | grep -F "herdr-chat's own install has it" >/dev/null || { echo "FAIL check-update: herdr-chat's install wasn't reported: $out"; fail=1; }
# --without-chat there leaves it too, but is remembered for when it's gone.
HERDR_APP_HOME="$theirs" "$src/scripts/update.sh" --without-chat >/dev/null
ok test -f "$theirs/mods/chat/.herdr-chat"
ok test -f "$theirs/data/herdr-t4/no-chat"

# rsync --delete would remove the installed entry, so the copied source must have one too.
bad_src="$tmp/bad-source"
bad_src_home="$tmp/bad-source-home"
mkdir -p "$bad_src/scripts" "$bad_src_home"
cp "$src/scripts/update.sh" "$bad_src/scripts/"
cp -R "$src/layouts" "$src/mods" "$src/extras" "$bad_src/"
mkdir "$bad_src/chat"
cp -R "$src/chat/host" "$src/chat/bin" "$src/chat/herdr-app" "$src/chat/package.json" "$src/chat/package-lock.json" "$bad_src/chat/"
mkdir "$bad_src/chat-host"
cp -R "$src/chat-host/Cargo.toml" "$src/chat-host/Cargo.lock" "$src/chat-host/src" "$bad_src/chat-host/"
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
is "$pages" "$layout" files,panel-empty,pulls,issues,review
is "$unique" "$layout" true

# Uninstall the extras while the layout still names them, including the Review bar in the tab row.
rm -rf "$app/mods/pulls-review" "$app/mods/review" "$app/mods/t4-theme-export"
update >/dev/null
is '[.. | objects | .mod? | strings | select(. == "pulls-review" or . == "review" or . == "t4-theme-export")]' "$layout" '[]'
is "$pages" "$layout" files,panel-empty,pulls,issues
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
ok test -f "$conflict/mods/chat/main.js"
HERDR_APP_HOME="$conflict" "$src/scripts/update.sh" >/dev/null
ok test ! -e "$conflict/mods/chat"
is .global.mine "$conflict/keys.json" binding
exit "$fail"
