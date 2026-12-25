"""What a run made, and how it goes again: each thing by its name, written down before it is made."""
import json
import os
import shlex
import subprocess
import tempfile

FOLDERS, LIST = "ledger-e2e-", "made"


class Refused(Exception):
    """The run can't begin or go on here; the words say what is missing."""


def words(*command, **more):
    """A program run to its end; its output when it fails is the error. It has a session of its own: when this
    run is stopped, the program and all it started are stopped first, so that nothing is made after the
    taking down."""
    process = subprocess.Popen(
        command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        start_new_session=True, **more,
    )
    try:
        said, _ = process.communicate()
    except BaseException:
        stop_all(process)
        raise
    if process.returncode != 0:
        raise Refused(f"{' '.join(command[:4])}: {said.strip()[-600:]}")
    return said


def stop_all(process):
    """The program and what it started: asked first, then ended."""
    for number in (15, 9):
        try:
            os.killpg(process.pid, number)
            process.wait(timeout=10)
        except ProcessLookupError:
            return
        except subprocess.TimeoutExpired:
            continue


class Made:
    """The list, in the run's own folder. Each line is a command that removes one thing. It is written before the
    thing is made, so every one of them must be content when there is nothing to remove."""

    def __init__(self, folder):
        self.file = f"{folder}/{LIST}"
        with open(self.file, "w") as file:
            file.write(f"{os.getpid()}\n")
        self.removals = []

    def will_be(self, *removal):
        """Say it before making it."""
        with open(self.file, "a") as file:
            file.write(json.dumps(removal) + "\n")
        self.removals.append(removal)

    def how_it_goes(self):
        """The same as commands, for a person."""
        folder = os.path.dirname(self.file)
        return [*(shlex.join(removal) for removal in reversed(self.removals)), f"rm -r {folder}"]

    def take_down(self):
        """All of it, the last one first. One that can't be removed doesn't keep the others; what is left is
        the answer."""
        left = []
        for removal in reversed(self.removals):
            try:
                words(*removal)
            except Refused as problem:
                left.append(f"{shlex.join(removal)}\n    {problem}")
        self.removals = []
        return left


def left_behind():
    """What runs that were killed left: nothing could take it down then. Named, with the words that remove it;
    whether it goes is not for this run to say."""
    here = tempfile.gettempdir()
    for name in sorted(os.listdir(here)):
        folder = f"{here}/{name}"
        if not name.startswith(FOLDERS) or os.stat(folder).st_uid != os.getuid():
            continue
        try:
            with open(f"{folder}/{LIST}") as file:
                process, *removals = file.read().splitlines()
        except (OSError, ValueError):
            continue
        if os.path.exists(f"/proc/{process}"):
            continue  # a run that is still going
        yield f"left by a run that was killed: {folder}. To remove it:"
        for removal in reversed(removals):
            yield f"  {shlex.join(json.loads(removal))}"
        yield f"  rm -r {folder}"
