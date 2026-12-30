#!/usr/bin/env python3
"""Fetch the pinned corpus files and check them against their hashes.

A file whose SHA-256 does not match is refused rather than written, because a corpus
that silently drifts is worse than no corpus: the compiler would be measured against
something nobody chose.
"""
import argparse, hashlib, json, os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = "https://raw.githubusercontent.com/cia-foundation/TempleOS/{commit}/{path}"


def load():
    with open(os.path.join(HERE, "manifest.json")) as f:
        return json.load(f)


def check(path, want):
    h = hashlib.sha256(open(path, "rb").read()).hexdigest()
    return h == want, h


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="verify files already present")
    ap.add_argument("--all", action="store_true", help="fetch every manifest entry, not just the missing")
    args = ap.parse_args()

    manifest = load()
    out = os.path.join(HERE, "files")
    os.makedirs(out, exist_ok=True)
    ok = bad = skipped = 0

    for entry in manifest["files"]:
        dest = os.path.join(out, entry["file"])
        if os.path.exists(dest) and not args.all:
            good, _ = check(dest, entry["sha256"])
            if good:
                ok += 1
                continue
            print(f"hash mismatch, refetching: {entry['file']}")
        if args.check:
            skipped += 1
            continue
        url = RAW.format(commit=manifest["commit"], path=entry["path"])
        tmp = dest + ".part"
        subprocess.run(["curl", "-fsSL", url, "-o", tmp], check=True)
        good, got = check(tmp, entry["sha256"])
        if not good:
            os.remove(tmp)
            print(f"REFUSED {entry['file']}: sha256 {got[:16]} does not match {entry['sha256'][:16]}")
            bad += 1
            continue
        os.replace(tmp, dest)
        ok += 1

    print(f"{ok} verified, {bad} refused, {skipped} missing")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
