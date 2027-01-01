"""Compares Brew Script with Python on equivalent programs.

    cargo build --release && python3 benchmarks/compare.py [BREWSCRIPT]

Each pair must print the same text. The time is the best of several runs, without the
start-up time of each interpreter, which is measured on an empty program.
"""

import subprocess
import sys
import tempfile
import time
from pathlib import Path

RUNS = 7
HERE = Path(__file__).resolve().parent


def best_time(command):
    best, output = float("inf"), ""
    for _ in range(RUNS):
        start = time.perf_counter()
        output = subprocess.run(command, capture_output=True, text=True, check=True).stdout
        best = min(best, time.perf_counter() - start)
    return best, output


def main():
    brewscript = sys.argv[1] if len(sys.argv) > 1 else HERE.parent / "target/release/brewscript"
    commands = {"brew": [str(brewscript)], "py": [sys.executable, "-I"]}
    with tempfile.NamedTemporaryFile() as empty:
        startup = {kind: best_time([*c, empty.name])[0] for kind, c in commands.items()}

    print(f"Python {sys.version.split()[0]}, best of {RUNS}, start-up excluded")
    print(f"{'program':<10} {'Brew Script':>12} {'Python':>10}   Brew Script is")
    for program in sorted(HERE.glob("*.brew")):
        seconds, outputs = {}, {}
        for kind, command in commands.items():
            total, outputs[kind] = best_time([*command, str(program.with_suffix(f".{kind}"))])
            seconds[kind] = max(total - startup[kind], 1e-6)
        if outputs["brew"] != outputs["py"]:
            sys.exit(f"{program.stem}: different results, {outputs}")
        ratio = seconds["brew"] / seconds["py"]
        verdict = f"{ratio:.1f}x slower" if ratio > 1 else f"{1 / ratio:.1f}x faster"
        times = f"{seconds['brew'] * 1000:>9.1f} ms {seconds['py'] * 1000:>7.1f} ms"
        print(f"{program.stem:<10} {times}   {verdict}")


if __name__ == "__main__":
    main()
