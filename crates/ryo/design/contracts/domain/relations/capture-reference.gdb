# Capture the first 1024 admitted catalog column lookups in the build-139 Django run.
set pagination off
set confirm off
set print thread-events off
set environment RAYON_NUM_THREADS 1
python
import gdb
import hashlib
import os
from pathlib import Path

image = Path(gdb.current_progspace().filename)
if hashlib.sha256(image.read_bytes()).hexdigest() != "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d":
    raise gdb.GdbError("This observer supports the frozen build-139 AArch64 image.")
output = Path(os.environ["RELATIONS_CAPTURE"])
reference_columns = dict(row.split("\t") for row in Path(os.environ["REFERENCE_COLUMNS"]).read_text().splitlines())
if len(reference_columns) != 80:
    raise gdb.GdbError("expected the original 80-relation catalog")
requests = []
answers = []
pending = {}
returns = {}
limit = 1024

def register(name):
    return int(gdb.parse_and_eval("$" + name))

def memory(address, size):
    return bytes(gdb.selected_inferior().read_memory(address, size))

def word(address):
    return int.from_bytes(memory(address, 8), "little")

def name(tag):
    # Look up the actual frozen name's pointer and length in service::name's static tables.
    base = register("pc") - 0x908c74
    table = base + 0x2b7168
    offset = int.from_bytes(memory(table + tag * 4, 4), "little", signed=True)
    length = memory(base + 0x2b7118 + tag, 1)[0]
    return memory(table + offset, length).decode("ascii")

class Returned(gdb.Breakpoint):
    def stop(self):
        record = pending.pop((gdb.selected_thread().global_num, register("pc")), None)
        if record is None:
            return False
        tag, output_pointer, relation = record
        length = word(output_pointer + 16)
        if not 0 < length < 256:
            raise gdb.GdbError("invalid reference column vector length")
        data = memory(word(output_pointer + 8), length * 2)
        if any(byte != tag for byte in data[::2]):
            raise gdb.GdbError("reference column returned for a different relation")
        requests.append(relation)
        # A single-variant Rust enum carries no payload; its padding has no meaning.
        columns = list(data[1::2]) if length > 1 else [0]
        names = reference_columns[relation].split(",")
        answers.append(",".join(names[index] for index in columns))
        if len(requests) == limit:
            entry.enabled = False
            for point in returns.values():
                point.enabled = False
        return False

class Columns(gdb.Breakpoint):
    def stop(self):
        tag = register("x1") & 255
        relation = name(tag)
        # The signed catalog moves these two relations to their languages.
        if relation in ("mention", "indent-region"):
            return False
        caller = register("x30")
        pending[gdb.selected_thread().global_num, caller] = (tag, register("x0"), relation)
        if caller not in returns:
            returns[caller] = Returned("*" + hex(caller), internal=True)
        return False

entry = Columns("*'_RNvNtNtNtCse2haJtrIhlS_13ryo_relations6domain9relations7service7columns'", internal=True)
end
run
python
if len(requests) != limit or len(answers) != limit:
    raise gdb.GdbError(f"incomplete column capture ({len(requests)} of {limit})")
for filename, lines in (("requests.capture", requests), ("columns.capture", answers)):
    with (output / filename).open("x", encoding="ascii", newline="\n") as stream:
        stream.write("\n".join(lines) + "\n")
print(f"{len(requests)} calls, {len(set(requests))} distinct relations")
end
