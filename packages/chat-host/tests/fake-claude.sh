#!/bin/sh
# A stand-in for `claude -p` in stream-json mode, enough for the adapter's process tests. It writes its argv to `argv`
# in its folder, whole, before it reads anything, its pid to `pid`, its session's id to `sid` and its environment to
# `env`. Any prompt is answered "ok", after what the
# prompt names:
#   crash     a record, a line on stderr, then exit 3
#   orphan    a background `sleep` left in its group, its pid in `orphan`
#   detach    the same, then exit 5 while the sleep holds stdout open
#   garbled   a line that isn't UTF-8 on stdout and on stderr, then more stderr than a pipe holds
#   flood     20 more text deltas, each a change of its own
echo $$ > pid
ps -o sid= -p $$ | tr -d ' ' > sid
env > env
printf '%s\n' "$@" > argv.tmp && mv argv.tmp argv
while IFS= read -r line; do
  case "$line" in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"req_1","response":{"models":[{"value":"opus","displayName":"Opus"}]}}}' ;;
    *'"type":"user"'*)
      uuid=$(printf '%s' "$line" | sed 's/.*"uuid":"\([^"]*\)".*/\1/')
      echo '{"type":"system","subtype":"session_state_changed","state":"running"}'
      echo "{\"type\":\"user\",\"isReplay\":true,\"uuid\":\"$uuid\",\"message\":{\"content\":\"x\"}}"
      case "$line" in
        *'"crash"'*) echo "boom: out of luck" >&2; exit 3 ;;
        *'"orphan"'*) sleep 300 & echo $! > orphan ;;
        *'"detach"'*) sleep 300 & echo $! > orphan; exit 5 ;;
        *'"garbled"'*) printf '\377\n'; printf '\377\n' >&2; head -c 300000 /dev/zero | tr '\0' x >&2; echo >&2 ;;
        *'"long"'*)
          echo '{"type":"assistant","message":{"id":"m0","role":"assistant","content":[{"type":"tool_use","id":"tu1","name":"Bash","input":{"command":"seq 30"}}]}}'
          out=$(seq 30 | paste -sd ' ' - | sed 's/ /\\n/g')
          printf '%s\n' "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"tool_use_id\":\"tu1\",\"type\":\"tool_result\",\"content\":\"$out\",\"is_error\":false}]}}" ;;
        *'"flood"'*) for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
            echo '{"type":"stream_event","api_message_id":"m1","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"."}}}'
          done ;;
      esac
      echo '{"type":"stream_event","api_message_id":"m1","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}}'
      echo 'not json: a warning the CLI printed'
      echo '{"type":"system","subtype":"session_state_changed","state":"idle"}' ;;
  esac
done
