"""Observe the pinned aarch64 reference image without changing its executable or Django inputs."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

IMAGE = "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d"
SOURCE = "django/db/models/query.py"
SOURCE_DIGEST = "3a3a1b115c2ce3d5f9d0dd3fc9fe8c5d08ca68d061c9c7eefa6fee74b4120b0c"


def observe():
    """Install non-stopping breakpoints for this image's aarch64 calling convention."""
    import gdb

    symbols = subprocess.check_output(
        ["nm", gdb.current_progspace().filename], text=True
    )
    by_address = {
        parts[0]: parts[-1]
        for line in symbols.splitlines()
        if len(parts := line.split()) == 3
    }
    index_symbol = "_RNvMse_NtCsbwHDuoAob04_12ryo_executor6finishNtB5_5Index"
    output = Path(os.environ["RYO_TABLE_OBSERVATIONS"])
    points = []
    result = {"index": {}, "row_keys": [], "columns": []}
    identity = None

    def read(address, size):
        return bytes(gdb.selected_inferior().read_memory(address, size))

    def words(address, count, width=8):
        raw = read(address, count * width)
        return [
            int.from_bytes(raw[i : i + width], "little")
            for i in range(0, len(raw), width)
        ]

    def word(address):
        return int.from_bytes(read(address, 8), "little")

    def register(name):
        return int(gdb.parse_and_eval("$" + name))

    class Hook(gdb.Breakpoint):
        def __init__(self, location, call, once=False):
            super().__init__(location, internal=True, temporary=once)
            self.call = call
            self.once = once

        def stop(self):
            if self.once:
                self.enabled = False
            self.call()
            return False

    def returned(callback):
        Hook("*" + hex(register("x30")), callback, True)

    def entry(name, callback):
        return Hook("*'" + name + "'", callback)

    def build():
        index = result["index"]
        if index:
            return
        target, count, vector = register("x0"), register("x1"), register("x2")
        keys = words(word(vector + 8), word(vector + 16))
        assert len(keys) == count
        index.update(
            keys=keys,
            keys_capacity=word(vector),
            fill_capacity=word(register("x3")),
            order_capacity=word(register("x4")),
            probes=[],
        )

        def retain():
            nonlocal identity
            identity = word(target + 32)
            index["rows"] = words(identity, word(target + 40), 4)

        returned(retain)

    def lookup():
        if identity is None or word(register("x0") + 32) != identity:
            return
        key = register("x1")

        def retain():
            result["index"]["probes"].append(
                [key, words(register("x0"), register("x1"), 4)]
            )

        returned(retain)

    def drop():
        if identity is not None and word(register("x0") + 32) == identity:
            for point in points:
                point.enabled = False

    def row_key():
        if len(result["row_keys"]) >= 32:
            return
        target, count = register("x0"), register("x2")
        cells = words(register("x1"), count)

        def retain():
            address = target + 8 if count <= 4 else word(target + 16)
            result["row_keys"].append([cells, words(address, count)])

        returned(retain)

    def column():
        if len(result["columns"]) >= 32:
            return
        target, table = register("x0"), register("x1")
        names = word(table + 24)
        data, count = word(names + 24), word(names + 32)
        names = [
            read(word(data + 24 * i + 8), word(data + 24 * i + 16)).decode()
            for i in range(count)
        ]
        kinds = word(table + 32)
        assert word(kinds + 32) == count
        kinds = list(read(word(kinds + 24), count))
        name = read(register("x2"), register("x3")).decode()

        def retain():
            tag, ordinal = words(target, 2)
            assert tag == 2**64 - 1
            result["columns"].append([names, kinds, name, ordinal])

        returned(retain)

    points.extend(
        [
            entry(index_symbol + "9from_keys", build),
            entry(index_symbol + "3get", lookup),
            entry(by_address["000000000055c674"], drop),
        ]
    )
    entry(by_address["000000000065e618"], row_key)
    entry(by_address["00000000006560e4"], column)

    def save(event):
        assert getattr(event, "exit_code", None) == 0
        output.write_bytes(
            b"RYOREPL1" + json.dumps(result, separators=(",", ":")).encode()
        )

    gdb.events.exited.connect(save)


def main():
    """Run the original pack's gate request with the file selection restricted to query.py."""
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("image", "pack", "request", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--cpu", type=int, default=min(os.sched_getaffinity(0)))
    args = parser.parse_args()
    if hashlib.sha256(args.image.read_bytes()).hexdigest() != IMAGE:
        parser.error("expected the pinned reference vec image")
    request = json.loads(args.request.read_bytes())
    if (
        hashlib.sha256((Path(request["root"]) / SOURCE).read_bytes()).hexdigest()
        != SOURCE_DIGEST
    ):
        parser.error("expected the pinned Django source")
    if len(request["selected_rules"]) != 413:
        parser.error("expected the 413-rule Ruff gate request")
    request["files"] = [SOURCE]
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        invocation = root / "request.json"
        invocation.write_text(json.dumps(request))
        capture = root / "django-index.bin"
        subprocess.run(
            [
                "taskset",
                "-c",
                str(args.cpu),
                "gdb",
                "-nx",
                "-batch",
                "-ex",
                "set pagination off",
                "-ex",
                "source " + str(Path(__file__).resolve()),
                "-ex",
                "run",
                "--args",
                str(args.image),
                str(args.pack),
                str(invocation),
                str(root / "findings.json"),
            ],
            check=True,
            env={**os.environ, "RYO_TABLE_OBSERVATIONS": str(capture)},
        )
        args.output.write_bytes(capture.read_bytes())


if os.environ.get("RYO_TABLE_OBSERVATIONS"):
    observe()
elif __name__ == "__main__":
    main()
