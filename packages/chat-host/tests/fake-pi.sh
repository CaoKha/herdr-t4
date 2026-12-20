#!/bin/sh
# A stand-in for `pi --mode rpc`, enough for the shell's part in Pi's dialogs. Every command is answered; a prompt
# starts a run that asks a select Pi stops waiting for after 300ms. An answer to it is written to `answered`.
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed 's/.*"id":"\([^"]*\)".*/\1/')
  case "$line" in
    *'"type":"extension_ui_response"'*) printf '%s\n' "$line" > answered ;;
    *'"type":"get_state"'*) echo "{\"type\":\"response\",\"id\":\"$id\",\"success\":true,\"data\":{\"sessionFile\":\"/s/1.jsonl\"}}" ;;
    *'"type":"prompt"'*)
      echo "{\"type\":\"response\",\"id\":\"$id\",\"success\":true,\"data\":{\"disposition\":\"started\"}}"
      echo '{"type":"agent_start"}'
      echo '{"type":"message_start","message":{"role":"user","content":"ask"}}'
      echo '{"type":"extension_ui_request","id":"d1","method":"select","title":"Pick","options":["A","B"],"timeout":300}' ;;
    *) echo "{\"type\":\"response\",\"id\":\"$id\",\"success\":true,\"data\":{}}" ;;
  esac
done
