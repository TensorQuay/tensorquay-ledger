#!/usr/bin/env bash
# A stand-in for the command line, for the runner's own tests. It answers by its first argument.
case "${1:-}" in
  reply)
    case "${2:-}" in
      ok) echo '{"ok":true,"type":"result","schema_version":1,"correlation_id":"c-1","result":{}}'; exit 0 ;;
      refused) echo "{\"ok\":false,\"type\":\"error\",\"schema_version\":1,\"correlation_id\":\"c-2\",\"error\":{\"code\":\"refused\",\"rule\":{\"id\":\"${3:-}\",\"layer\":\"invariant\"},\"message\":\"refused\",\"facts\":{},\"retry\":false}}"; exit 2 ;;
      no-correlation) echo '{"ok":true,"type":"result","schema_version":1,"result":{}}'; exit 0 ;;
      ok-but-exit-2) echo '{"ok":true,"type":"result","schema_version":1,"correlation_id":"c-4","result":{}}'; exit 2 ;;
    esac ;;
  garbage) echo "hello, this is not a reply"; exit 0 ;;
  state)   # "state hash": a hash of the stand-in's record, kept in the file named by STUB_STATE
    if [ -f "${STUB_STATE:-}" ]; then sha256sum < "$STUB_STATE" | cut -c1-64; else echo "empty"; fi; exit 0 ;;
  sneaky)  # refuses, as "reply refused" does, but writes to the record all the same
    echo "a hidden write" >> "${STUB_STATE:?}"
    echo "{\"ok\":false,\"type\":\"error\",\"schema_version\":1,\"correlation_id\":\"c-5\",\"error\":{\"code\":\"refused\",\"rule\":{\"id\":\"${2:-}\",\"layer\":\"invariant\"},\"message\":\"refused\",\"facts\":{},\"retry\":false}}"; exit 2 ;;
  hang) exec sleep 30 ;;
  exit) exit "${2:-0}" ;;
  count-args) shift; printf '{"ok":true,"type":"result","schema_version":1,"correlation_id":"c-3","result":{"count":%d}}\n' "$#"; exit 0 ;;
esac
echo "stub: unknown request" >&2; exit 64
