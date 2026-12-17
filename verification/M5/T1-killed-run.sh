#!/usr/bin/env bash
# M5, task 1, the proof end to end: a test killed with SIGKILL part way through leaves no test service behind.
#   verification/M5/T1-killed-run.sh
# The property test (KER-017) runs for about forty seconds against a service of its own. Once that service answers,
# the test process (the service's parent) is killed with SIGKILL, as a break run's `timeout` or a closed terminal
# would. Before task 1, its service was left running for ever with process 1 as its parent. Now the system closes
# the pipe to the service's input, and the service stops by itself.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f .dev/local.env ] && . .dev/local.env
binary="$(readlink -f target/debug/ledgerd)"
services() { # the test services of this repository that are running: one pid a line
  for dir in /proc/[0-9]*; do
    [ -O "$dir" ] || continue
    exe="$(readlink "$dir/exe" 2>/dev/null)" || continue
    [ "${exe% (deleted)}" = "$binary" ] || continue
    tr '\0' '\n' < "$dir/environ" 2>/dev/null | grep -qx 'LEDGER_STOP_WITH_STDIN=1' && echo "${dir#/proc/}"
  done
}
before="$(services | wc -l)"
echo "test services running before: $before"
scripts/capped cargo build -q --tests -p ledgerd
scripts/capped cargo test -q -p ledgerd --test property > /dev/null 2>&1 &
service=""
for _ in $(seq 1 600); do
  service="$(services | head -1)"
  [ -n "$service" ] && break
  sleep 0.1
done
[ -n "$service" ] || { echo "FAIL: the test's service never started"; exit 1; }
test_process="$(awk '/^PPid:/ { print $2 }' "/proc/$service/status")"
echo "the test's service is running, and its parent is the test process: $(tr '\0' ' ' < "/proc/$test_process/cmdline" | sed "s|$root|.|g" | cut -c1-80)"
sleep 2
kill -KILL "$test_process"
echo "the test process is killed with SIGKILL"
gone=""
for i in $(seq 1 50); do
  if ! kill -0 "$service" 2>/dev/null; then gone="$i"; break; fi
  sleep 0.1
done
wait 2>/dev/null
if [ -n "$gone" ]; then
  echo "its service stopped by itself within $((gone * 100)) ms"
else
  echo "FAIL: its service is still running 5 s later, with parent $(awk '/^PPid:/ { print $2 }' "/proc/$service/status" 2>/dev/null)"
  kill -TERM "$service" 2>/dev/null
  exit 1
fi
after="$(services | wc -l)"
echo "test services running after: $after"
[ "$after" -eq "$before" ] || { echo "FAIL: $after test services left, $before before"; exit 1; }
echo "killed-run: a test killed part way leaves no service behind"
