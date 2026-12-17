#!/usr/bin/env bash
# A stand-in for tql, for the replay's own tests. It writes each call, one line, to $FAKE_LOG and answers:
# "balance list" with the envelope in the file $FAKE_BALANCES; a call that contains $FAKE_FAIL_ON with the error
# $FAKE_FAIL_CODE (2 refused by the rule $FAKE_RULE, 4 invalid); everything else with a result, marked as a replay
# when $FAKE_REPLAYED is 1 (a record that holds the world already).
printf '%s\n' "$*" >> "${FAKE_LOG:?}"
if [ "${1:-} ${2:-}" = "balance list" ]; then cat "${FAKE_BALANCES:?}"; exit 0; fi
if [ -n "${FAKE_FAIL_ON:-}" ] && [[ "$*" == *"$FAKE_FAIL_ON"* ]]; then
  case "${FAKE_FAIL_CODE:-4}" in
    2) echo "{\"ok\":false,\"type\":\"error\",\"schema_version\":1,\"correlation_id\":\"f-2\",\"error\":{\"code\":\"refused\",\"rule\":{\"id\":\"${FAKE_RULE:-account.no-negative}\",\"layer\":\"kernel\"},\"message\":\"refused\",\"facts\":{},\"retry\":false}}"; exit 2 ;;
    *) echo '{"ok":false,"type":"error","schema_version":1,"correlation_id":"f-4","error":{"code":"invalid","rule":null,"message":"invalid","facts":{},"retry":false}}'; exit 4 ;;
  esac
fi
replayed=false; [ "${FAKE_REPLAYED:-}" = 1 ] && replayed=true
echo "{\"ok\":true,\"type\":\"result\",\"schema_version\":1,\"correlation_id\":\"f-1\",\"idempotency_key\":null,\"replayed\":$replayed,\"state_token\":null,\"result\":{},\"warnings\":[]}"
exit 0
