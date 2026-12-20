#!/bin/sh
# A stand-in for `codex app-server`, enough for the shell's part: every request is answered; a turn asks to run a
# command, and once answered (written to `answered`) runs it and ends.
case "$*" in (*app-server) ;; (*) echo "not app-server: $*" >&2; exit 2 ;; esac
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed 's/^{"id":\([0-9]*\).*/\1/')
  t='"threadId":"t-9"'
  case "$line" in
    *'"method":"thread/start"'*) echo "{\"id\":$id,\"result\":{\"thread\":{\"id\":\"t-9\"}}}" ;;
    *'"method":"turn/start"'*)
      echo "{\"id\":$id,\"result\":{\"turn\":{\"id\":\"u-1\"}}}"
      echo "{\"method\":\"item/completed\",\"params\":{$t,\"item\":{\"type\":\"userMessage\",\"id\":\"m\",\"content\":[{\"type\":\"text\",\"text\":\"go\"}]}}}"
      echo "{\"method\":\"item/started\",\"params\":{$t,\"item\":{\"type\":\"commandExecution\",\"id\":\"x\",\"command\":\"ls\"}}}"
      echo "{\"method\":\"item/commandExecution/requestApproval\",\"id\":0,\"params\":{$t,\"itemId\":\"x\"}}" ;;
    '{"id":0,"result"'*)
      printf '%s\n' "$line" > answered
      echo "{\"method\":\"serverRequest/resolved\",\"params\":{$t,\"requestId\":0}}"
      echo "{\"method\":\"item/completed\",\"params\":{$t,\"item\":{\"type\":\"commandExecution\",\"id\":\"x\",\"command\":\"ls\",\"status\":\"completed\",\"exitCode\":0}}}"
      echo "{\"method\":\"item/completed\",\"params\":{$t,\"item\":{\"type\":\"agentMessage\",\"id\":\"a\",\"text\":\"done\"}}}"
      echo "{\"method\":\"turn/completed\",\"params\":{$t,\"turn\":{\"id\":\"u-1\",\"status\":\"completed\"}}}" ;;
    *'"method"'*'"id"'* | '{"id"'*'"method"'*) echo "{\"id\":$id,\"result\":{}}" ;;
  esac
done
