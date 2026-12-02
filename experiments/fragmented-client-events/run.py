"""Compare two bundled Promise clients in fresh Electron renderers on Windows."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile


def run(electron, bundles, rounds, output, repeats):
    modes = ("small", "medium", "large", "http")
    rows = []
    for i in range(rounds):
        offset = i % len(modes)
        for mode in modes[offset:] + modes[:offset]:
            order = list(bundles)
            if (i + modes.index(mode)) % 2:
                order.reverse()
            for name in order:
                with tempfile.TemporaryDirectory(prefix="redcode-event-bench-") as temp:
                    result = Path(temp) / "metrics.json"
                    args = [
                        electron,
                        Path(__file__).with_name("bench.cjs").resolve(),
                        bundles[name],
                        mode,
                        result,
                        Path(temp) / "profile",
                    ]
                    env = {**os.environ, "REDCODE_EVENT_BENCH_REPEATS": str(repeats)}
                    subprocess.run(
                        args,
                        check=True,
                        timeout=90,
                        env=env,
                        creationflags=subprocess.CREATE_NO_WINDOW,
                    )
                    sample = json.loads(result.read_text())
                rows.append(dict(round=i + 1, variant=name, **sample))
                output.write_text(json.dumps(rows, indent=2))
                print(
                    f"{i+1} {mode} {name}: {sample['elapsedMs']:.1f} ms, {sample['peakMiB']:.1f} MiB",
                    flush=True,
                )
    for mode in modes:
        for name in bundles:
            group = [r for r in rows if r["scenario"] == mode and r["variant"] == name]
            medians = {
                key: round(statistics.median(r[key] for r in group), 2)
                for key in ("elapsedMs", "cpuMs", "peakMiB", "peakBeforeMiB")
            }
            print(mode, name, medians)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("electron", "baseline", "candidate", "output"):
        parser.add_argument("--" + arg, required=True, type=Path)
    parser.add_argument("--rounds", type=int, default=10)
    parser.add_argument(
        "--repeats",
        type=int,
        default=1,
        help="Subscriptions measured together per renderer for cumulative CPU",
    )
    args = parser.parse_args()
    if min(args.rounds, args.repeats) < 1:
        parser.error("rounds and repeats must be positive")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    run(
        args.electron.resolve(),
        {"baseline": args.baseline.resolve(), "candidate": args.candidate.resolve()},
        args.rounds,
        args.output,
        args.repeats,
    )
