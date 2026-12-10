#!/usr/bin/env python3
"""Check Git's index and optionally reachable commits for private artifacts."""
import argparse
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PRIVATE_DIRS = {"outputs", "work", "data", "backups", "recovered-sites", "logs", "target", "vendor"}
PRIVATE_NAMES = {"credentials.json", "client.cnf", ".env"}
PRIVATE_SUFFIX = re.compile(r"\.(?:app|dmg|sql(?:\.gz)?|sqlite\w*|db|tar(?:\.gz)?|zip|log(?:\.gz|\.\d+)?)$")
SECRET = re.compile(
    rb"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----"
    rb"|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}"
    rb"|(?:AKIA|ASIA)[A-Z0-9]{16}"
)

def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)

def private_path(name):
    parts = Path(name.lower()).parts
    filename = parts[-1]
    return (
        any(part in PRIVATE_DIRS or part.endswith(".app") for part in parts)
        or filename in PRIVATE_NAMES
        or (filename.startswith(".env.") and filename != ".env.example")
        or bool(PRIVATE_SUFFIX.search(filename))
    )

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--history", action="store_true", help="also check all locally reachable commits")
    args = parser.parse_args()
    entries = set()
    for record in git("ls-files", "--stage", "-z").split(b"\0"):
        if record:
            metadata, name = record.split(b"\t", 1)
            mode, oid, _ = metadata.decode().split()
            if mode != "160000":
                entries.add((oid, name.decode(errors="replace")))

    if args.history:
        for commit in git("rev-list", "--all").decode().splitlines():
            for record in git("ls-tree", "-r", "-z", commit).split(b"\0"):
                if record:
                    metadata, name = record.split(b"\t", 1)
                    _, kind, oid = metadata.decode().split()
                    if kind == "blob":
                        entries.add((oid, name.decode(errors="replace")))

    bad_blobs = {
        oid for oid in {oid for oid, _ in entries}
        if SECRET.search(git("cat-file", "blob", oid))
    }
    issues = set()
    for oid, name in entries:
        if private_path(name):
            issues.add(("private artifact path", name))
        if oid in bad_blobs:
            issues.add(("credential signature", name))
    for reason, name in sorted(issues):
        print(f"{reason}: {name!r}")
    if issues:
        return 1
    print(f"Checked {len(entries)} path/blob pairs. No private artifact paths or tested credential signatures found.")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
