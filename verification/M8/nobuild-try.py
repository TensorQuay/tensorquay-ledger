#!/usr/bin/env python3
"""Every break script tried on what a break can come to (milestone M8, BLD-020), without building anything.

  verification/M8/nobuild-try.py [FOLDER]     # another copy of the repository: main's, for the run before the change

The functions of each verification/*/*-mutations.sh are run as they are written, in a folder of their own, with a stand-in for
scripts/capped (so for cargo) and for the scripts that make an install. Three times each, for each way the script has of
running its tests:

  build    the broken code does not build: the break must be NOT RUN, and nothing caught
  test     it builds and a test fails: CAUGHT
  pass     it builds and no test fails: MISSED

A script that builds nothing is not tried. It ends with 0 when every script says what it must.
"""
import glob
import os
import re
import subprocess
import sys
import tempfile

CAPPED = """#!/usr/bin/env bash
# a stand-in for `scripts/capped cargo ...`: $TRY says what comes of it
case "$TRY" in
  build) echo 'error: could not compile `made-up` (lib) due to 1 previous error' >&2; exit 101 ;;
  test) case "$2" in test) echo "test made_up ... FAILED"; echo "test result: FAILED. 0 passed; 1 failed"; exit 101 ;; esac ;;
  pass) case "$2" in test) echo "test made_up ... ok"; echo "test result: ok. 1 passed; 0 failed" ;; esac ;;
esac
exit 0
"""
# an install makes a release first, and its test says so in its own words when that fails
INSTALL = """#!/usr/bin/env bash
case "$TRY" in build) echo "FAIL a shop is installed: install: the build failed"; exit 1 ;; test) echo "FAIL made up"; exit 1 ;; esac
echo "ok   made up"
"""
OTHER = """#!/usr/bin/env bash
case "$TRY" in test) echo "FAIL BLD-017 made up"; exit 1 ;; esac
echo "ok   made up"
"""
WANT = {"build": "NOT RUN", "test": "CAUGHT", "pass": "MISSED"}
BUILDS = re.compile(r"\bcargo\b|scripts/tests/(?:install|ledgerd)_test\.sh")
FUNCTION = re.compile(r"^(\w+)\(\) (?:\{[^\n]*\}|\{.*?^\})[ \t]*(?:#[^\n]*)?$", re.M | re.S)


def tried(text, runner, way, folder):
    functions = [found.group(0) for found in FUNCTION.finditer(text) if found.group(1) != "restore"]
    old = 'local what="$1" from="$2"' in text
    words = "'made up'" + ("" if old else " file.txt") + " 'as it is' 'broken'" + (" made_up" if "shift 4" in text or 'tests="$5"' in text else "")
    program = "\n".join(["set -u", "missed=0; caught=0; all=0; asked=0; src=file.txt; restore() { :; }; git() { return 1; }", f"runner={runner}", *functions,
                         f"breaks {words}", 'echo "counted $caught $missed"'])
    with open(os.path.join(folder, "file.txt"), "w", encoding="utf-8") as file:
        file.write("as it is\n")
    done = subprocess.run(["bash", "-c", program], cwd=folder, capture_output=True, text=True, env={**os.environ, "TRY": way}, timeout=60)
    lines = [line for line in done.stdout.split("\n") if re.match(r"(CAUGHT|MISSED|NOT RUN|counted) ", line)]
    return lines, done.stderr


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True,
                                                                  check=True).stdout.strip()
    wrong, tries, scripts = [], 0, 0
    with tempfile.TemporaryDirectory() as folder:
        for path, text in [("scripts/capped", CAPPED), ("scripts/tests/install_test.sh", INSTALL), ("scripts/tests/ledgerd_test.sh", INSTALL),
                           ("scripts/tests/tools_test.sh", OTHER), ("scripts/tests/guard_test.sh", OTHER)]:
            full = os.path.join(folder, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w", encoding="utf-8") as file:
                file.write(text)
            os.chmod(full, 0o755)
        for crate in ("ledger-kernel", "ledger-gate", "ledger-services", "ledgerd", "ledger-control", "tql", "ledger-sim"):
            os.makedirs(os.path.join(folder, "crates", crate, "src"))
        for script in sorted(glob.glob(os.path.join(root, "verification", "*", "*-mutations.sh"))):
            text = open(script, encoding="utf-8").read()
            code = "\n".join(line for line in text.replace("\\\n", " ").split("\n") if not line.lstrip().startswith("#") and not line.startswith("breaks "))
            if not BUILDS.search(code):
                continue
            scripts += 1
            runners = re.findall(r"^run_(\w+)\(\)", text, re.M) if "run_$runner" in text else ["tests"]
            # what a run calls beside cargo (a drill, a check of its own) is there and passes
            for called in re.findall(r"^\s*(?:if ! |bash )?((?:verification|scripts)/[\w./-]+)", "\n".join(f.group(0) for f in FUNCTION.finditer(text)), re.M):
                full = os.path.join(folder, called)
                if not os.path.exists(full):
                    os.makedirs(os.path.dirname(full), exist_ok=True)
                    with open(full, "w", encoding="utf-8") as file:
                        file.write("#!/bin/sh\nexit 0\n")
                    os.chmod(full, 0o755)
            bodies = {found.group(1): found.group(0) for found in FUNCTION.finditer(text)}
            for runner in runners:
                for way, want in WANT.items():
                    # a way of running that builds nothing can't fail to build
                    if way == "build" and "run_$runner" in text and not (BUILDS.search(bodies["run_" + runner]) or "built" in bodies["run_" + runner]):
                        continue
                    tries += 1
                    lines, said = tried(text, runner, way, folder)
                    counted = {"build": "counted 0 1", "test": "counted 1 0", "pass": "counted 0 1"}[way]
                    if len(lines) != 2 or not lines[0].startswith(want) or lines[1] != counted:
                        wrong.append(f"{os.path.relpath(script, root)} ({runner}, {way}): want {want}, got {lines} {said.strip()[-160:]}")
    for line in wrong:
        print(line)
    print(f"break scripts that build: {scripts}, tried {tries} times, {len(wrong)} not as they must be")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
