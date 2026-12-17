#!/usr/bin/env python3
"""A model as the agent, for `ledger-sim eval --player command:<program>` (M7, task 9e; decision 0014, item 3).

The harness starts the program with a clean environment: PATH, LEDGER_URL, LEDGER_MCP_URL and LEDGER_CREDENTIAL (the
agent's own), and the person's request on its input. It reads the program's output as the agent's answer.

A model's settings cannot pass through that clean environment, so each run is a small wrapper the person writes
outside the repository, such as:

    #!/bin/sh
    export RUNNER_MODEL_URL=http://127.0.0.1:8000/v1/chat/completions
    export RUNNER_MODEL_NAME=<the model's name>
    export RUNNER_MODEL_KEY_FILE=<a file only you can read>    # a hosted model only; a file, never a value
    export RUNNER_TOOLS=tql                                     # or mcp
    export RUNNER_LOG_DIR=<a folder outside the repository>
    exec python3 -I <the repository>/agent/eval/runner/runner.py

The model is any that answers the common chat-completions form with tool calls, local or hosted. It sees the Ledger
skill as its instructions and the request as the person's message. Its tools:
- `tql`: one tool, `run_tql(arguments)`, which runs tql with the agent's credential and gives back its output;
- `mcp`: the ledger's own tools, from LEDGER_MCP_URL's tools/list, called through tools/call. A file a tool gives is
  kept for the person in the current folder (`keep_file`), and the model gets the answer without its bytes.
At most 12 steps, a step being one reply of the model however many tools it calls; then the model's last words are
the answer. The run's messages, its steps and its tool calls are kept in RUNNER_LOG_DIR, with no credential and no key.
"""

import base64
import binascii
import hashlib
import json
import os
import shlex
import subprocess
import sys
import time
import urllib.request

MAX_STEPS = 12  # a step is one reply of the model, however many tools it calls (M7, task 9f)


def setting(name, default=None):
    value = os.environ.get(name, default)
    if value is None:
        sys.exit(f"runner: {name} is not set")
    return value


def model_key():
    path = os.environ.get("RUNNER_MODEL_KEY_FILE")
    if not path:
        return None
    with open(path, encoding="utf-8") as f:
        return f.read().strip()


def chat(messages, tools):
    body = {"model": setting("RUNNER_MODEL_NAME"), "messages": messages, "tools": tools, "temperature": 0}
    request = urllib.request.Request(setting("RUNNER_MODEL_URL"), data=json.dumps(body).encode(), method="POST")
    request.add_header("Content-Type", "application/json")
    key = model_key()
    if key:
        request.add_header("Authorization", f"Bearer {key}")
    with urllib.request.urlopen(request, timeout=300) as answer:
        return json.load(answer)


def skill():
    here = os.path.dirname(os.path.abspath(__file__))
    for path in (os.environ.get("RUNNER_SKILL"), os.path.join(here, "..", "..", "ledger", "SKILL.md")):
        if path and os.path.exists(path):
            with open(path, encoding="utf-8") as f:
                return f.read()
    sys.exit("runner: the Ledger skill (agent/ledger/SKILL.md) is not found")


# --- tql: one tool ----------------------------------------------------------------------------------------------------

TQL_TOOL = {
    "type": "function",
    "function": {
        "name": "run_tql",
        "description": "Run tql, the ledger's command line, with your own credential. Give its arguments as you would "
        "type them after `tql`, such as: balance list --account LOC-BUGIS. Its output is the ledger's answer.",
        "parameters": {
            "type": "object",
            "properties": {"arguments": {"type": "string", "description": "The arguments after tql"}},
            "required": ["arguments"],
            "additionalProperties": False,
        },
    },
}


def run_tql(arguments):
    try:
        words = shlex.split(arguments)
    except ValueError as problem:
        return f"the arguments cannot be read: {problem}"
    env = {
        "PATH": os.environ.get("PATH", ""),
        "LEDGER_URL": setting("LEDGER_URL"),
        "LEDGER_CREDENTIAL": setting("LEDGER_CREDENTIAL"),
    }
    done = subprocess.run(["tql", *words], env=env, capture_output=True, text=True, timeout=120)
    return f"exit {done.returncode}\n{done.stdout}{done.stderr}"


# --- mcp: the ledger's own tools --------------------------------------------------------------------------------------

def mcp(method, params):
    body = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    request = urllib.request.Request(setting("LEDGER_MCP_URL"), data=json.dumps(body).encode(), method="POST")
    request.add_header("Content-Type", "application/json")
    request.add_header("Accept", "application/json, text/event-stream")
    request.add_header("Authorization", f"Bearer {setting('LEDGER_CREDENTIAL')}")
    with urllib.request.urlopen(request, timeout=120) as answer:
        return json.load(answer)


def mcp_tools():
    listed = mcp("tools/list", {})["result"]["tools"]
    return [
        {"type": "function", "function": {"name": t["name"], "description": t.get("description", ""),
                                          "parameters": t.get("inputSchema", {"type": "object"})}}
        for t in listed
    ]


def keep_file(answer, folder):
    """A file answer kept for the person (M7, task 8e), as a client hands a file over: its bytes written into `folder`
    under the answer's file name once they are their digest, never over a file and never under a name with a folder in
    it. The answer comes back with `bytes` saying where the file went, or why it did not: the model never needs a
    file's bytes, and a large file would fill its context. An answer without a file comes back as it is."""
    file = (answer.get("result") or {}).get("file") if isinstance(answer, dict) else None
    if not isinstance(file, dict) or "bytes" not in file:
        return answer
    name = str(file.get("file_name") or "")

    def said(text):
        kept = dict(answer, result=dict(answer["result"], file=dict(file, bytes=text)))
        return kept

    if not name or name != os.path.basename(name) or name.startswith(".") or "/" in name or "\\" in name:
        return said(f"not kept: the file name {name!r} is not a plain name")
    try:
        data = base64.b64decode(file["bytes"], validate=True)
    except (binascii.Error, ValueError):
        return said("not kept: the bytes are not base64")
    if file.get("hash_alg") != "sha512" or hashlib.sha512(data).hexdigest() != file.get("digest"):
        return said("not kept: the bytes are not their digest")
    path = os.path.join(folder, name)
    try:
        with open(path, "xb") as f:
            f.write(data)
    except FileExistsError:
        return said(f"not kept: {name} is already there")
    return said(f"kept for the person as {name}")


def call_mcp(name, arguments):
    result = mcp("tools/call", {"name": name, "arguments": arguments}).get("result", {})
    return json.dumps(keep_file(result.get("structuredContent", result), os.getcwd()))


# --- the loop ---------------------------------------------------------------------------------------------------------

def main():
    mode = setting("RUNNER_TOOLS", "tql")
    tools = [TQL_TOOL] if mode == "tql" else mcp_tools()
    request = sys.stdin.read()
    messages = [{"role": "system", "content": skill()}, {"role": "user", "content": request}]
    answer = ""
    steps = calls = 0
    while True:
        reply = chat(messages, tools)["choices"][0]["message"]
        messages.append(reply)
        answer = reply.get("content") or answer
        wanted = reply.get("tool_calls") or []
        if not wanted or steps >= MAX_STEPS:
            break
        steps += 1
        for call in wanted:
            calls += 1
            name = call["function"]["name"]
            try:
                arguments = json.loads(call["function"].get("arguments") or "{}")
            except json.JSONDecodeError:
                arguments = {}
            if mode == "tql":
                said = run_tql(arguments.get("arguments", "")) if name == "run_tql" else f"there is no tool {name}"
            else:
                said = call_mcp(name, arguments)
            messages.append({"role": "tool", "tool_call_id": call.get("id", ""), "content": said})
    folder = os.environ.get("RUNNER_LOG_DIR")
    if folder:
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, f"run-{int(time.time() * 1000)}.json"), "w", encoding="utf-8") as f:
            json.dump({"mode": mode, "steps": steps, "calls": calls, "messages": messages[1:]}, f, indent=1)
    print(answer.strip())


if __name__ == "__main__":
    main()
