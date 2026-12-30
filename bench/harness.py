#!/usr/bin/env python3
"""HolyC++ benchmark harness, phase 0.

One command reproduces the table: cold build, warm rebuild after a one-line edit,
and timed runs, for every language arm that is installed. Every run must print the
workload's golden line; a run whose output differs is recorded as a failure and its
timings are thrown away, so a fast wrong answer can never look like a win.

Method follows anomalyco/blood-benchmarks (same five workloads, same golden outputs,
isolated caches, per-child peak RSS via wait4, medians). Workload sources are theirs.

Usage:
  python3 run.py                 # all arms and workloads
  python3 run.py --arms c --workloads hello,sieve
  python3 run.py --runs 5
"""
import argparse, json, os, shutil, statistics, subprocess, sys, time

ROOT = os.path.dirname(os.path.abspath(__file__))

# Workloads are fetched from the pinned commit of the published suite instead of
# being vendored here, so this repository redistributes no third-party source.
WORKLOAD_COMMIT = "510e46f8465c8fdc10e6c19ef990510a5fadd637"
RAW = ("https://raw.githubusercontent.com/anomalyco/blood-benchmarks/" + WORKLOAD_COMMIT + "/benches/compile-time/langs")


def ensure_workloads():
    """Fetch the five programs and their go.mod files once, into workloads/."""
    os.makedirs(os.path.join(ROOT, "workloads", "c"), exist_ok=True)
    for w in WORKLOADS:
        d = os.path.join(ROOT, "workloads", "go", w)
        os.makedirs(d, exist_ok=True)
        for rel, dst in ((f"c/{w}.c", os.path.join(ROOT, "workloads", "c", f"{w}.c")),
                         (f"go/{w}/main.go", os.path.join(d, "main.go")),
                         (f"go/{w}/go.mod", os.path.join(d, "go.mod"))):
            if not os.path.exists(dst):
                subprocess.run(["curl", "-fsSL", f"{RAW}/{rel}", "-o", dst], check=True)
OUT = os.path.join(ROOT, "out")
RECEIPTS = os.path.join(ROOT, "receipts")

WORKLOADS = {
    "hello": "hello",
    "sieve": "664579 3203324994356",
    "mandelbrot": "1588053 18172482385931557598",
    "nbody": "-169075164 -169083134",
    "heapsort": "14304028541628899468",
}

ARMS = {
    "c": {
        "lang": "C (gcc 11.4)",
        "source": "workloads/c/{w}.c",
        "build": ["gcc", "-O2", "-std=c11", "-o", "prog", "{src}", "-lm"],
        "run": ["./prog"],
        "cache_env": {},
    },
    "go": {
        "lang": "Go 1.26",
        "source": "workloads/go/{w}",
        "build": ["go", "build", "-o", "prog", "."],
        "run": ["./prog"],
        "cache_env": {"GOCACHE": "cache/go-build", "GOPATH": "cache/gopath"},
        "env_literal": {"GOTOOLCHAIN": "local"},
    },
    "rust": {"lang": "Rust (rustc)", "missing": "rustc is not installed on this host"},
    "blood": {"lang": "Blood", "missing": "the Blood toolchain is not installed on this host"},
    "calx": {"lang": "Calx", "missing": "the Calx toolchain is not installed on this host"},
    "holyc": {"lang": "HolyC++", "missing": "no HolyC++ compiler exists yet; this is the arm being built"},
}


def run_measured(argv, cwd, env):
    """Run argv, return (stdout bytes, wall seconds, peak RSS KiB, exit code)."""
    r, w = os.pipe()
    start = time.perf_counter()
    pid = os.fork()
    if pid == 0:  # child
        try:
            os.close(r)
            os.dup2(w, 1)
            os.dup2(w, 2)
            os.close(w)
            os.chdir(cwd)
            os.execvpe(argv[0], argv, env)
        finally:
            os._exit(127)
    os.close(w)
    chunks = []
    while True:
        b = os.read(r, 65536)
        if not b:
            break
        chunks.append(b)
    os.close(r)
    _, status, usage = os.wait4(pid, 0)
    wall = time.perf_counter() - start
    code = os.waitstatus_to_exitcode(status) if hasattr(os, "waitstatus_to_exitcode") else status
    return b"".join(chunks), wall, usage.ru_maxrss, code


def base_env(stage):
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.path.join(stage, "cache", "home"),
        "TMPDIR": os.path.join(stage, "cache", "tmp"),
        "XDG_CACHE_HOME": os.path.join(stage, "cache", "xdg"),
        "LC_ALL": "C",
    }
    return env


def stage_workload(arm, wl):
    stage = os.path.join(OUT, "work", arm, wl)
    if os.path.isdir(stage):
        shutil.rmtree(stage)
    os.makedirs(os.path.join(stage, "cache", "home"), exist_ok=True)
    os.makedirs(os.path.join(stage, "cache", "tmp"), exist_ok=True)
    os.makedirs(os.path.join(stage, "cache", "xdg"), exist_ok=True)
    src = ARMS[arm]["source"].format(w=wl)
    srcpath = os.path.join(ROOT, src)
    if os.path.isdir(srcpath):
        dst = os.path.join(stage, "src")
        shutil.copytree(srcpath, dst)
        workdir = dst
    else:
        dst = os.path.join(stage, os.path.basename(src))
        shutil.copy2(srcpath, dst)
        workdir = stage
    return stage, dst, workdir


def measure_arm(arm, wl, runs):
    spec = ARMS[arm]
    stage, dst, workdir = stage_workload(arm, wl)
    env = base_env(stage)
    for k, v in spec.get("cache_env", {}).items():
        env[k] = os.path.join(stage, v)
    for k, v in spec.get("env_literal", {}).items():
        env[k] = v
    build = [a.format(src=os.path.basename(dst) if os.path.isfile(dst) else "src") for a in spec["build"]]
    rec = {"arm": arm, "workload": wl}

    out, wall, rss, code = run_measured(build, workdir, env)
    rec["cold_build"] = {"wall_ms": round(wall * 1000, 1), "peak_rss_mib": round(rss / 1024, 1), "exit": code}
    if code != 0:
        rec["error"] = out.decode("utf-8", "replace")[-400:]
        return rec

    # one-line edit, then rebuild with the same cache
    target = dst if os.path.isfile(dst) else os.path.join(dst, "main.go")
    with open(target, "a") as f:
        f.write("\n// bench-edit\n")
    out2, wall2, rss2, code2 = run_measured(build, workdir, env)
    rec["warm_rebuild"] = {"wall_ms": round(wall2 * 1000, 1), "peak_rss_mib": round(rss2 / 1024, 1), "exit": code2}

    times, rsses, ok = [], [], True
    for _ in range(runs):
        out3, wall3, rss3, code3 = run_measured(spec["run"], workdir, env)
        text = out3.decode("utf-8", "replace").strip()
        if code3 != 0 or text != WORKLOADS[wl]:
            ok = False
            rec["golden_mismatch"] = {"exit": code3, "got": text[:200], "want": WORKLOADS[wl]}
            break
        times.append(wall3 * 1000)
        rsses.append(rss3 / 1024)
    if ok:
        rec["run"] = {
            "median_ms": round(statistics.median(times), 2),
            "min_ms": round(min(times), 2),
            "peak_rss_mib": round(max(rsses), 1),
            "runs": runs,
            "golden": WORKLOADS[wl],
        }
    return rec


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--arms", default=",".join(ARMS))
    ap.add_argument("--workloads", default=",".join(WORKLOADS))
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--scale", action="store_true", help="run the compile-time scale ladder instead")
    ap.add_argument("--rungs", default="small,medium")
    args = ap.parse_args()
    if args.scale:
        return run_scale(args)
    ensure_workloads()

    arms = [a.strip() for a in args.arms.split(",") if a.strip()]
    wls = [w.strip() for w in args.workloads.split(",") if w.strip()]
    os.makedirs(OUT, exist_ok=True)
    os.makedirs(RECEIPTS, exist_ok=True)

    results, skipped = [], []
    for arm in arms:
        if "missing" in ARMS[arm]:
            skipped.append({"arm": arm, "reason": ARMS[arm]["missing"]})
            continue
        for wl in wls:
            rec = measure_arm(arm, wl, args.runs)
            results.append(rec)
            state = "ok" if "run" in rec else "FAILED"
            line = f"{arm:6} {wl:11} {state:6}"
            if "cold_build" in rec:
                line += f" cold {rec['cold_build']['wall_ms']:>8.1f} ms {rec['cold_build']['peak_rss_mib']:>6.1f} MiB"
            if "warm_rebuild" in rec:
                line += f" | warm {rec['warm_rebuild']['wall_ms']:>7.1f} ms"
            if "run" in rec:
                line += f" | run {rec['run']['median_ms']:>9.2f} ms {rec['run']['peak_rss_mib']:>6.1f} MiB"
            print(line, flush=True)

    receipt = {
        "created": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "host": {"machine": os.uname().machine, "cpus": os.cpu_count(), "python": sys.version.split()[0]},
        "method": {
            "workloads": "anomalyco/blood-benchmarks benches/compile-time, same five programs and golden stdout",
            "cold_build": "fresh staged copy, isolated HOME/GOCACHE/GOPATH/XDG/TMPDIR",
            "warm_rebuild": "one appended comment line, same cache",
            "run": "median of N runs, peak RSS from wait4 per child",
            "rule": "a run whose stdout differs from the golden line is a failure and its timings are discarded",
        },
        "results": results,
        "skipped": skipped,
    }
    path = os.path.join(RECEIPTS, "receipt-" + time.strftime("%Y%m%d-%H%M%S") + ".json")
    with open(path, "w") as f:
        json.dump(receipt, f, indent=2)
    print("\nreceipt:", path)
    if skipped:
        print("skipped:", ", ".join(f"{s['arm']} ({s['reason']})" for s in skipped))
    bad = [r for r in results if "run" not in r]
    if bad:
        print("FAILED:", ", ".join(f"{r['arm']}/{r['workload']}" for r in bad))
        sys.exit(1)




RUNGS = {"small": 206, "medium": 35700, "large": 1045000}


def generate(path, lines):
    """A chain of functions, each calling the next, ending in a checksum."""
    n = max(4, (lines - 7) // 3)
    with open(path, "w") as f:
        f.write("#include <stdio.h>\n#include <stdint.h>\n")
        for i in range(n):
            f.write(f"static uint64_t f{i}(uint64_t x) {{ x = x * 6364136223846793005ULL + {i}ULL; return x ^ (x >> 33); }}\n")
        f.write("int main(void) { uint64_t x = 1;\n")
        for i in range(n):
            f.write(f"  x = f{i}(x);\n")
        f.write('  printf("%llu\\n", (unsigned long long)x);\n  return 0;\n}\n')
        f.flush()
        have = sum(1 for _ in open(path))
        if have < lines:
            f.write("// pad\n" * (lines - have))
    return sum(1 for _ in open(path))


def measure_scale(rung, lines, runs):
    d = os.path.join(OUT, "scale", rung)
    os.makedirs(d, exist_ok=True)
    src = os.path.join(d, "gen.c")
    actual = generate(src, lines)
    env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": d, "LC_ALL": "C"}
    check = []
    for _ in range(runs):
        _, wall, rss, code = run_measured(["gcc", "-O0", "-fsyntax-only", "gen.c"], d, env)
        if code != 0:
            return {"rung": rung, "lines": actual, "error": "syntax check failed"}
        check.append((wall, rss))
    build = []
    for _ in range(runs):
        _, wall, rss, code = run_measured(["gcc", "-O2", "-o", "gen", "gen.c"], d, env)
        if code != 0:
            return {"rung": rung, "lines": actual, "error": "build failed"}
        build.append((wall, rss))
    return {
        "rung": rung,
        "lines": actual,
        "check_ms": round(statistics.median([w for w, _ in check]) * 1000, 1),
        "check_rss_mib": round(max(r for _, r in check) / 1024, 1),
        "build_ms": round(statistics.median([w for w, _ in build]) * 1000, 1),
        "build_rss_mib": round(max(r for _, r in build) / 1024, 1),
        "compiler": "gcc 11.4 -O2",
    }




def run_scale(args):
    os.makedirs(OUT, exist_ok=True)
    os.makedirs(RECEIPTS, exist_ok=True)
    rows = []
    for rung in [r.strip() for r in args.rungs.split(",") if r.strip()]:
        r = measure_scale(rung, RUNGS[rung], args.runs)
        rows.append(r)
        if "error" in r:
            print(f"{rung:7} {r['lines']:>9} lines  FAILED: {r['error']}", flush=True)
        else:
            print(f"{rung:7} {r['lines']:>9} lines  check {r['check_ms']:>8.1f} ms {r['check_rss_mib']:>7.1f} MiB"
                  f" | build {r['build_ms']:>9.1f} ms {r['build_rss_mib']:>7.1f} MiB", flush=True)
    path = os.path.join(RECEIPTS, "scale-" + time.strftime("%Y%m%d-%H%M%S") + ".json")
    json.dump({"created": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
               "method": "generated C, one function per two lines, chained calls; median of N compiles",
               "rows": rows}, open(path, "w"), indent=2)
    print("\nreceipt:", path)


if __name__ == "__main__":
    main()
