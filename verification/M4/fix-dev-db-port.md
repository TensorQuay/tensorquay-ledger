# Verification report: a fix to the tools: the database tests take a port that nothing can take from them

| | |
|---|---|
| Milestone | M4 (found by the commit hook of task 9 and the publish check of #49; the fault is in M1's tool tests) |
| Date | 1 December 2026 |
| Verdict | **Verified** |

## The fault

The tests of `scripts/dev-db` start a throwaway PostgreSQL of their own, on a random port from 20000 to 39999. On
this machine, the ports from 32768 up are the ones taken for outgoing connections, and for every service that a test
starts on "port 0". A port drawn from that part could already be in use. `docker run` then failed with "address
already in use", and eleven of the tool tests failed at once.

It happened twice in one night. The first time (task 9's commit), 52 test services left over from stopped break runs
held ports in that range. The second time (the publish check of #49), nothing was left over, and the draw simply met
a busy port. Each time a second run passed, so the fault looked like a flaky check, not a fault of the tests.

## The fix

`scripts/free-port` gives a port from 20000 to just below the machine's range for outgoing connections (read from
`/proc/sys/net/ipv4/ip_local_port_range`, 32768 here). The port is never one that any socket holds at the time, in
any state. It draws at random first, then tries each port in order, and fails naming the range if none is free. The
database tests take their port from it.

## What it must do

| Case | Test (`scripts/tests/tools_test.sh`) | Result |
|---|---|---|
| Two hundred draws, each from 20000 and below the range of outgoing connections | `free-port: a port from 20000, below the range of outgoing connections (32768), every time` | Passed |
| A port a socket is listening on is never given (a listener of the test's own, and a range of that one port) | `free-port: a port that is listening is never given` | Passed |
| An empty range is named | `free-port: an empty range is named` | Passed |
| The database tests, on the port it gives | the eleven `dev-db` tests | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-dev-db-port.red.log` | Before the fix: the three new tests fail (no `free-port`); so do the database tests, which take their port from it |
| `evidence/fix-dev-db-port.green.log` | After it: 42 tool tests pass |
| `evidence/fix-dev-db-port-check.green.log` | The whole check |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/fix-dev-db-port-mutation.red.log` | Three breaks, three caught: the range reaching into the ports of outgoing connections; a port a socket holds given anyway; an empty range not named |

## Not covered

The test services that a stopped break run leaves behind are not cleaned up by this fix. They no longer get in the
database tests' way, but they still hold memory and connections until they are stopped. A test service that ends with
its test is a change to every end-to-end test file, and it goes into M5's tools.
