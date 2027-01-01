#!/usr/bin/env python3
"""REQ-0.3 / REQ-0.5: fail when any text file has a BOM, CRLF, or mojibake.

Usage: python scripts/check_encoding.py [--fix]   (--fix strips BOM and CRLF only)
"""
import os
import re
import subprocess
import sys

EXT = (".rs", ".toml", ".json", ".md", ".sql", ".ps1", ".sh", ".py", ".html", ".js", ".css", ".yml", ".ts", ".tsx")
SKIP = {".git", "target", "node_modules", "dist"}

def untracked_files(root: str) -> set[str]:
    """Files git does not track yet (and does not ignore), as repo-relative '/' paths.

    A file someone dropped into the tree is checked the moment it is added to git (the pre-commit
    hook and CI both run this script then); until then it cannot make the build of the committed
    files red. If git cannot answer, nothing is skipped (fail closed)."""
    try:
        out = subprocess.run(
            ["git", "ls-files", "--others", "--exclude-standard", "-z"],
            cwd=root, capture_output=True, check=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return set()
    return {p.decode("utf-8", "replace") for p in out.split(b"\0") if p}
MOJIBAKE = re.compile("\u00c3[\u0080-\u00bf]|\u00e1\u00bb|\u00e2\u20ac|\u00c4[\u0080-\u00bf]|\u00c6\u00b0|\u00e1\u00ba")

def main() -> int:
    fix = "--fix" in sys.argv
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    bad = 0
    untracked = untracked_files(root)
    skipped: list[str] = []
    for d, dirs, files in os.walk(root):
        dirs[:] = [x for x in dirs if x not in SKIP]
        for f in files:
            if not f.endswith(EXT):
                continue
            p = os.path.join(d, f)
            rel = os.path.relpath(p, root)
            if rel.replace("\\", "/") in untracked:
                skipped.append(rel)
                continue
            raw = open(p, "rb").read()
            changed = False
            if raw.startswith(b"\xef\xbb\xbf"):
                if fix:
                    raw = raw[3:]
                    changed = True
                else:
                    print(f"BOM   {rel}")
                    bad += 1
            if b"\r\n" in raw and not f.endswith(".ps1"):
                if fix:
                    raw = raw.replace(b"\r\n", b"\n")
                    changed = True
                else:
                    print(f"CRLF  {rel}")
                    bad += 1
            if changed:
                open(p, "wb").write(raw)
            try:
                text = raw.decode("utf-8")
            except UnicodeDecodeError as e:
                print(f"UTF8  {rel}: {e}")
                bad += 1
                continue
            if rel.replace("\\", "/") == "scripts/check_encoding.py":
                continue
            for i, line in enumerate(text.split("\n"), 1):
                if MOJIBAKE.search(line):
                    print(f"MOJI  {rel}:{i}: {line.strip()[:90]}")
                    bad += 1
    for rel in skipped:
        print(f"NOTE  not checked yet (untracked, checked when added to git): {rel}")
    print("encoding check:", "OK" if bad == 0 else f"{bad} problem(s)")
    return 0 if bad == 0 else 1

if __name__ == "__main__":
    sys.exit(main())
