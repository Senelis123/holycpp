#!/usr/bin/env python3
"""Choose the corpus sample and pin it by hash.

The sample is chosen by a seed, not by hand, so nobody can quietly drop the files the
compiler finds hard. Every file is pinned by SHA-256 at one commit of the mirror, and
`fetch.py` refuses a file whose hash has changed since.

    python3 sample.py --add 75     # extend the sample to 100 files
    python3 sample.py --count 25 --seed 7   # rebuild from scratch
"""
import argparse, hashlib, json, os, random, subprocess, sys
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
API = "https://api.github.com/repos/cia-foundation/TempleOS/git/trees/{commit}?recursive=1"
RAW = "https://raw.githubusercontent.com/cia-foundation/TempleOS/{commit}/{path}"
SOURCE = "https://github.com/cia-foundation/TempleOS"
COMMIT = "4d1bf28c658e44af590045eb2b910eab1e0d1b60"
EXTENSIONS = (".HC", ".HH")


def tree():
    url = API.format(commit=COMMIT)
    with urllib.request.urlopen(url) as r:
        data = json.load(r)
    paths = [
        e["path"]
        for e in data["tree"]
        if e["type"] == "blob" and e["path"].upper().endswith(EXTENSIONS)
    ]
    return sorted(paths)


def sha256(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


def fetch(path, dest):
    url = RAW.format(commit=COMMIT, path=path)
    subprocess.run(["curl", "-fsSL", url, "-o", dest], check=True)
    return os.path.getsize(dest), sha256(dest)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--count", type=int, default=25)
    ap.add_argument("--add", type=int, default=0, help="add this many files to the existing manifest")
    ap.add_argument("--seed", type=int, default=7)
    args = ap.parse_args()

    manifest_path = os.path.join(HERE, "manifest.json")
    manifest = json.load(open(manifest_path)) if os.path.exists(manifest_path) else {
        "source": SOURCE,
        "commit": COMMIT,
        "licence": "public domain (TempleOS, Terry A. Davis)",
        "files": [],
    }
    manifest["source"] = SOURCE
    manifest["commit"] = COMMIT
    manifest["licence"] = "public domain (TempleOS, Terry A. Davis)"

    paths = tree()
    have = {e["path"] for e in manifest["files"]}
    taken = {e["file"] for e in manifest["files"]}
    pool = [p for p in paths if p not in have]

    rng = random.Random(args.seed)
    if args.add:
        wanted = rng.sample(pool, min(args.add, len(pool)))
    else:
        manifest["files"] = []
        taken = set()
        wanted = rng.sample(paths, min(args.count, len(paths)))

    out = os.path.join(HERE, "files")
    os.makedirs(out, exist_ok=True)
    added = 0
    for path in sorted(wanted):
        name = os.path.basename(path)
        if name in taken:
            # Two directories can hold the same file name; keep both, rename the second.
            stem, ext = os.path.splitext(name)
            name = f"{stem}__2{ext}"
        dest = os.path.join(out, name)
        if os.path.exists(dest) and sha256(dest) and name in taken:
            size, digest = os.path.getsize(dest), sha256(dest)
        else:
            size, digest = fetch(path, dest)
        manifest["files"].append(
            {
                "path": path,
                "file": name,
                "bytes": size,
                "sha256": digest,
                "ascii": all(b < 128 for b in open(dest, "rb").read()),
            }
        )
        taken.add(name)
        added += 1

    manifest["files"].sort(key=lambda e: e["file"])
    total = len(manifest["files"])
    manifest["note"] = (
        f"{total} files sampled at random (seed {args.seed}) from the "
        f"{len(paths)} .HC and .HH files in the mirror, then hash-pinned. "
        "Fetched and checked, never edited."
    )
    with open(manifest_path, "w") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    print(f"added {added}, manifest now {total} files")


if __name__ == "__main__":
    sys.exit(main())
