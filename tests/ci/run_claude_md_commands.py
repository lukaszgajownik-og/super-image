"""US-005: run every command from CLAUDE.md exactly as written.

Usage: python3 -I tests/ci/run_claude_md_commands.py <repo_root> [timeout_s] [--list]

The slow half of crates/rs-cli/tests/us005_acceptance.rs (US-005).
Commands: every line of every fenced code block whose first word is a known
executable (cargo, python3, git, rustup), plus inline `cargo ...` spans.
Each runs with `bash -eo pipefail -c`, like a GitHub Actions step.
"""
import re
import subprocess
import sys
import time

args = [a for a in sys.argv[1:] if not a.startswith("--")]
root = args[0] if args else "."
limit = int(args[1]) if len(args) > 1 else 1800
text = open(f"{root}/CLAUDE.md", encoding="utf-8").read()
cmds = []
for block in re.findall(r"^\s*```[^\n]*\n(.*?)^\s*```", text, re.S | re.M):
    for line in block.splitlines():
        line = line.strip()
        if line.split(" ")[0] in {"cargo", "python3", "git", "rustup"}:
            cmds.append(("block", line))
for span in re.findall(r"`(cargo [^`]+)`", text):
    if ("inline", span) not in cmds and ("block", span) not in cmds:
        cmds.append(("inline", span))
if "--list" in sys.argv:
    for kind, c in cmds:
        print(kind, c)
    sys.exit(0)
fail = 0
for kind, c in cmds:
    t = time.time()
    try:
        p = subprocess.run(["bash", "-eo", "pipefail", "-c", c], cwd=root,
                           capture_output=True, text=True, timeout=limit)
        rc = p.returncode
        tail = (p.stdout + p.stderr).strip().splitlines()[-3:]
    except subprocess.TimeoutExpired:
        rc, tail = "TIMEOUT", []
    dt = time.time() - t
    ok = rc == 0
    fail += not ok
    print(f"[{'PASS' if ok else 'FAIL'}] ({kind}, {dt:6.1f}s, rc={rc}) {c}", flush=True)
    if not ok:
        for line in tail:
            print("        " + line)
print(f"\n{len(cmds)} commands, {fail} failed")
sys.exit(1 if fail else 0)
