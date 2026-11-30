#!/usr/bin/env python3
"""US-003 N-3 N-7 N-10: black-box check of .github/workflows/ci.yml.

Lives outside the Cargo workspace because parsing YAML in Rust would add a
dependency. Needs Python 3.8+ and PyYAML.

    python3 -I tests/ci/check_workflow.py          # structure only
    python3 -I tests/ci/check_workflow.py --run    # and run every step

Structure checks: the file is valid YAML; it runs on every push to any
branch and on pull requests; one job has a Linux/macOS/Windows matrix with
fail-fast off and bash as the shell; every `uses:` is pinned to a full
commit SHA; every gate command from docs/process.md is a step of that job,
in the order of the gate; the wasm32 build is a step of its own.

With --run, every `run:` step is executed in order from the repository
root, the way GitHub runs a `shell: bash` step
(`bash --noprofile --norc -eo pipefail`), with the workflow `env:` and the
step's own `env:`.
"""

import os
import re
import subprocess
import sys
import time
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "ci.yml"
PROCESS = ROOT / "docs" / "process.md"
SHA = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")

failures = []


def check(cond, msg):
    print(("ok    " if cond else "FAIL  ") + msg)
    if not cond:
        failures.append(msg)


def gate_commands():
    text = PROCESS.read_text(encoding="utf-8")
    section = text.split("## Bramka jakości", 1)[1]
    block = section.split("```", 2)[1]
    return [l.strip() for l in block.splitlines()[1:] if l.strip()]


def main():
    run = "--run" in sys.argv[1:]
    raw = WORKFLOW.read_bytes()
    check(b"\r" not in raw, "ci.yml has LF line endings")
    check(b"\t" not in raw, "ci.yml has no tabs (YAML forbids tab indentation)")
    doc = yaml.safe_load(raw)
    check(isinstance(doc, dict), "ci.yml is a YAML mapping")

    # PyYAML follows YAML 1.1, where the key `on` is the boolean True.
    on = doc.get("on", doc.get(True))
    check(isinstance(on, dict), "`on:` is a mapping")
    push = on.get("push") or {}
    check("push" in on and push.get("branches") in (None, ["**"], ["*", "**"])
          and "branches-ignore" not in push and "paths" not in push,
          "runs on every push to every branch")
    check("pull_request" in on, "runs on pull requests")

    jobs = doc.get("jobs") or {}
    check(len(jobs) >= 1, "has at least one job")
    gate = gate_commands()
    check(len(gate) == 4, f"docs/process.md lists 4 gate commands: {gate}")
    gate_job = None
    for name, job in jobs.items():
        runs = [s.get("run", "") for s in job.get("steps", [])]
        lines = [l.strip() for r in runs for l in r.splitlines()]
        if all(g in lines for g in gate):
            gate_job = (name, job, runs, lines)
    check(gate_job is not None, "one job runs every gate command verbatim")
    if gate_job is None:
        return
    name, job, runs, lines = gate_job

    os_list = ((job.get("strategy") or {}).get("matrix") or {}).get("os") or []
    check(job.get("runs-on") == "${{ matrix.os }}", f"{name}: runs-on uses matrix.os")
    for prefix in ("ubuntu-", "macos-", "windows-"):
        check(any(str(o).startswith(prefix) for o in os_list), f"{name}: matrix has {prefix}*")
    check((job.get("strategy") or {}).get("fail-fast") is False,
          f"{name}: fail-fast is off, every OS reports")
    shell = ((job.get("defaults") or {}).get("run") or {}).get("shell")
    check(shell == "bash", f"{name}: steps run in bash on every OS")
    check(isinstance(job.get("timeout-minutes"), int), f"{name}: has a timeout")

    idx = [lines.index(g) for g in gate]
    check(idx == sorted(idx), f"{name}: gate commands are in the order of the gate")
    wasm_steps = [r for r in runs if "wasm32-unknown-unknown" in r]
    check(len(wasm_steps) == 1 and wasm_steps[0].strip() == gate[3],
          f"{name}: wasm32 build is a separate step with only the gate command")
    check(any("cargo metadata --locked" in l for l in lines), f"{name}: checks Cargo.lock")

    for jname, j in jobs.items():
        for s in j.get("steps", []):
            if "uses" in s:
                check(bool(SHA.match(s["uses"])), f"{jname}: `{s['uses']}` pinned to a full SHA")
            check(("uses" in s) != ("run" in s), f"{jname}: step `{s.get('name')}` has uses xor run")

    if not run:
        return
    env = dict(os.environ)
    env.update({k: str(v) for k, v in (doc.get("env") or {}).items()})
    for var in ("RUSTUP_TOOLCHAIN", "CARGO_TARGET_DIR", "RUSTFLAGS"):
        env.pop(var, None)
    for s in job.get("steps", []):
        if "run" not in s:
            continue
        start = time.monotonic()
        step_env = dict(env)
        step_env.update({k: str(v) for k, v in (s.get("env") or {}).items()})
        p = subprocess.run(["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", s["run"]],
                           cwd=ROOT, env=step_env, capture_output=True, text=True)
        secs = time.monotonic() - start
        check(p.returncode == 0, f"step `{s.get('name')}` exits 0 ({secs:.1f}s)")
        if p.returncode != 0:
            print(p.stdout[-4000:], p.stderr[-4000:], sep="\n")


if __name__ == "__main__":
    main()
    print(f"\n{len(failures)} failure(s)")
    sys.exit(1 if failures else 0)
