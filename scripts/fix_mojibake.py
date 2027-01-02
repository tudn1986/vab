#!/usr/bin/env python3
"""REQ-0.3: repair UTF-8 text that was decoded as cp1252 and re-saved.

Only lines that match the mojibake pattern are touched; each repaired line is printed
so a person can compare it by eye before committing.
"""
import re
import sys

MOJIBAKE = re.compile("\u00c3[\u0080-\u00bf]|\u00e1\u00bb|\u00e2\u20ac|\u00c4[\u0080-\u00bf]|\u00c6\u00b0|\u00e1\u00ba")

def to_bytes(s: str) -> bytes:
    out = bytearray()
    for ch in s:
        try:
            out += ch.encode("cp1252")
        except UnicodeEncodeError:
            if ord(ch) < 256:
                out += ch.encode("latin-1")
            else:
                raise
    return bytes(out)

def main(path: str) -> int:
    text = open(path, encoding="utf-8").read()
    lines = text.split("\n")
    fixed = 0
    for i, line in enumerate(lines):
        if not MOJIBAKE.search(line):
            continue
        try:
            new = to_bytes(line).decode("utf-8")
        except (UnicodeEncodeError, UnicodeDecodeError) as e:
            print(f"SKIP {i + 1}: {e}")
            continue
        lines[i] = new
        fixed += 1
        print(f"{i + 1}: {new.strip()[:110]}")
    open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
    print("fixed", fixed)
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
