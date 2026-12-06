# Record the first active FileWords during the pinned single-file Django run.
# SYMBOLS_CAPTURE names a new output file. See build-notes.md for the request and command.
set pagination off
set confirm off
set print thread-events off
set environment RAYON_NUM_THREADS 1
python
import hashlib
import os
from pathlib import Path
import gdb

image = Path(gdb.current_progspace().filename)
expected_image = "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d"
if hashlib.sha256(image.read_bytes()).hexdigest() != expected_image:
    raise gdb.GdbError("This capture reads the layout of the pinned build-139 AArch64 image.")
output = Path(os.environ["SYMBOLS_CAPTURE"])
base = []
initial = []
events = []
store = None
worker = None
active = None
returns = {}

def register(name):
    return int(gdb.parse_and_eval("$" + name))

def memory(address, size):
    return bytes(gdb.selected_inferior().read_memory(address, size)) if size else b""

def pointer(address):
    return int.from_bytes(memory(address, 8), "little")

def slots(words):
    # WordSet begins with a Vec<Box<str>>. Each box is a data pointer and a length.
    data = pointer(words + 8)
    count = pointer(words + 16)
    return [memory(pointer(data + i * 16), pointer(data + i * 16 + 8)) for i in range(count)]

class Returned(gdb.Breakpoint):
    def stop(self):
        global active
        if active is not None and gdb.selected_thread().global_num == worker:
            events.append((active, register("x0")))
            active = None
        return False

def observe(data_register, length_register):
    global active
    active = memory(register(data_register), register(length_register))
    caller = register("x30")
    if caller not in returns:
        returns[caller] = Returned("*" + hex(caller), internal=True)

class Intern(gdb.Breakpoint):
    def stop(self):
        global store, worker, base, initial
        address = register("x0")
        if store is None:
            store = address
            worker = gdb.selected_thread().global_num
            # FileWords has a private WordSet followed by its base Arc. The Arc header is 16 bytes.
            base = slots(pointer(store + 64) + 16)
            initial = slots(store)
        if store == address and worker == gdb.selected_thread().global_num:
            assert active is None
            observe("x1", "x2")
        return False

class Added(gdb.Breakpoint):
    def stop(self):
        # The compiler inlines some intern calls. Catch their direct additions at the same WordSet.
        # A tail call from an already-observed intern returns to the same caller exactly once.
        if store == register("x0") and worker == gdb.selected_thread().global_num and active is None:
            observe("x2", "x3")
        return False

Intern("ryo_language::domain::facts::service::intern", internal=True)
Added("*_RNvNtNtNtCs7DDa5wt3Vb_12ryo_language6domain5facts7service5added", internal=True)
end
run
python
assert store is not None and events and active is None
ids = {word: index for index, word in enumerate(base + initial)}
assert len(ids) == len(base) + len(initial)
start = 0
longest = range(0)
for index, (word, observed) in enumerate(events):
    if word not in ids:
        if index - start > len(longest):
            longest = range(start, index)
        start = index + 1
        ids[word] = len(ids)
    if ids[word] != observed:
        raise gdb.GdbError(f"unobserved dictionary mutation before event {index}")
if len(events) - start > len(longest):
    longest = range(start, len(events))

def integer(value):
    return value.to_bytes(4, "little")

def spelling(word):
    return integer(len(word)) + word

with output.open("xb") as payload:
    payload.write(b"RYS1")
    for value in [len(base), len(initial), len(events), longest.start, len(longest)]:
        payload.write(integer(value))
    for word in base + initial:
        payload.write(spelling(word))
    for word, assigned in events:
        payload.write(integer(assigned) + spelling(word))
print(f"{len(base)} base, {len(initial)} own, {len(events)} intern, {len(longest)} consecutive hits")
end
