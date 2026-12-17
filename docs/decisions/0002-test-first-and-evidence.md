# 0002. Test first, and a verification report with evidence for every module

| | |
|---|---|
| Date | 24 November 2026 |
| Status | Decided by the founder as a hard rule (PRD, D11 and F-VE-6) |
| Rules | `../DEV-RULES.md` |

## Decision

- Every function and module is built red, green, refactor. The failing run before the code and the passing run
  after it are both kept.
- Evidence is captured by `scripts/verify`, never written by hand: the whole output, the exit code, the commit, the
  time and the tool versions. An image of the session is made from the log by `scripts/term-shot`.
- The capture tool replaces the repository's own path, the home directory and the temporary directory with `.`, `~`
  and `<tmp>`. Nothing else in a log is changed.
- Every evidence file is listed with its SHA-256 in the milestone's manifest. `scripts/audit-evidence` recomputes
  them, and is part of `scripts/check`.
- Two hooks enforce the rules on every commit: the check must pass, and a commit that changes code names its
  report in a `Verified-by:` line.

## Limits, stated plainly

- Hooks run on the developer's machine. Until the repository is on a host that runs the same check, a hook can be
  switched off by a person; the rule forbids it, nothing prevents it.
- An image made from a log is for the reader. The log is the authority.
- Names that must not appear in public files are kept in a list on each machine, outside the repository.
