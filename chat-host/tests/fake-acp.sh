#!/bin/sh
# A stand-in for `<agent> acp`, enough for the shell's part: every request is answered; a prompt asks to run a
# command, and once answered (written to `answered`) runs it and ends.
case "$*" in (acp) ;; (*) echo "not acp: $*" >&2; exit 2 ;; esac
s='"sessionId":"s-9"'
update() { echo "{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{$s,\"update\":$1}}"; }
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"session/new"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{$s}}" ;;
    *'"method":"session/prompt"'*)
      prompt=$id
      update '{"sessionUpdate":"tool_call","toolCallId":"x","name":"bash","rawInput":{"command":"ls"}}'
      echo "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"session/request_permission\",\"params\":{$s,\"toolCall\":{\"toolCallId\":\"x\"},\"options\":[{\"optionId\":\"ok\",\"name\":\"Allow\",\"kind\":\"allow_once\"}]}}" ;;
    '{"jsonrpc":"2.0","id":0,"result"'*)
      printf '%s\n' "$line" > answered
      update '{"sessionUpdate":"tool_call_update","toolCallId":"x","status":"completed"}'
      update '{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"done"}}'
      echo "{\"jsonrpc\":\"2.0\",\"id\":$prompt,\"result\":{\"stopReason\":\"end_turn\"}}" ;;
    *'"method"'*) [ -n "$id" ] && echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}" ;;
  esac
done
