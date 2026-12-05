"""Compare product CLI zero-file startup costs in a single pinned gate window on Linux."""

import json
import os
from pathlib import Path
from statistics import median
import runpy
import sys
import tempfile
import time

QUERY = 'let functions = select * from "function"; emit functions subject "file" key("span");'


def run(binary, root):
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        arguments = [binary, "query", "run", "--root", root, "--text", QUERY]
        actions = [(os.POSIX_SPAWN_DUP2, stdout.fileno(), 1), (os.POSIX_SPAWN_DUP2, stderr.fileno(), 2)]
        start = time.monotonic_ns()
        pid = os.posix_spawn(binary, arguments, os.environ, file_actions=actions)
        _, status, usage = os.wait4(pid, 0)
        wall = (time.monotonic_ns() - start) / 1e6
        stdout.seek(0)
        stderr.seek(0)
        answer = stdout.read(), stderr.read()
        if status or answer[1]:
            raise SystemExit(f"{binary} startup failed: status={status}, stderr={answer[1]!r}")
        return answer, (wall, (usage.ru_utime + usage.ru_stime) * 1000, usage.ru_maxrss / 1024)


def main(reference, candidate):
    binaries = [str(Path(path).resolve(strict=True)) for path in (reference, candidate)]
    samples = [[], [], [], []]
    with tempfile.TemporaryDirectory() as root:
        expected = None
        for first, second in ((0, 1), (2, 3)):
            for order in ((first, second), (second, first), (first, second)):
                for arm in order:
                    answer, costs = run(binaries[int(arm == 3)], root)
                    if expected is None:
                        expected = answer
                    if answer != expected or min(costs) <= 0 or os.listdir(root):
                        raise SystemExit("invalid startup answer, nonempty root or nonpositive measurement")
                    samples[arm].append(costs)
    rules = runpy.run_path(str(Path(__file__).resolve().parents[5] / "tm-int/scripts/gate_rule.py"))
    marks = []
    for index, metric in enumerate(("startup_wall", "startup_cpu", "startup_rss")):
        cell = "ryo/" + metric
        left, right, base, new = [[row[index] for row in arm] for arm in samples]
        spread = [rules["spread"](cell, arm) for arm in (left, right)]
        gap = rules["gap"](cell, left, right)
        nf = max(gap, min(spread)) if metric in rules["TIMING"] else gap
        mark, _, delta = rules["verdict"](cell, base, new, {"nf": nf, "self_spread": max(spread)})
        print(json.dumps(dict(metric=metric, calibration=[left, right], reference=base, candidate=new,
                              reference_median=median(base), median=median(new), nf=nf, delta=delta, verdict=mark)))
        marks.append(mark)
    if "FAIL" in marks:
        return 1
    return 2 if "NO-VERDICT" in marks else 0


if __name__ == "__main__":
    raise SystemExit(main(*sys.argv[1:]))
