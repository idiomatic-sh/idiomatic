"""Check that independent provider replays dispatch every advertised production key."""

from dataclasses import dataclass


@dataclass(frozen=True)
class DispatchedKey:
    """One-based slot selected in the production KeyedFillItem::KEYS slice."""

    count: int
    ordinal: int


def fill_clock(operation, count, points, entry):
    """A fill selector prices the one lent provider dispatch, including its children."""
    if not operation.startswith("fill."):
        return None
    fills = [p for p in points if p["point"].endswith((".fill", ".fill_key"))]
    if (
        count != 1
        or len(fills) != 1
        or fills[0]["calls"] != 1
        or entry not in (None, fills[0]["point"])
    ):
        raise ValueError(f"{operation}: expected one production fill clock")
    return fills[0]["point"]


def sample_key(metrics, points):
    """Verify the key and the inclusive interval for one completed production call."""
    keyed = [(name, values) for name, values in points if name.endswith(".fill_key")]
    for name, values in points:
        if ("key_count" in values or "key_ordinal" in values) and not name.endswith(
            ".fill_key"
        ):
            raise ValueError("key counters must belong to the production keyed fill")
    if not keyed:
        return None
    if len(keyed) != 1 or any(name.endswith(".fill") for name, _ in points):
        raise ValueError("expected one keyed fill per selected sample")
    _, interval = keyed[0]
    if any(interval[clock] != metrics[clock] for clock in ("wall_ns", "thread_cpu_ns")):
        raise ValueError("keyed replay did not time the production call")
    key = DispatchedKey(int(interval["key_count"]), int(interval["key_ordinal"]))
    if interval["calls"] != "1" or not 1 <= key.ordinal <= key.count:
        raise ValueError(f"invalid production key dispatch {key}")
    return key


def dispatched_key(transcript: str, *, required: bool = False) -> DispatchedKey | None:
    """Each verified REPLAY owns the points that precede the next sample or suite summary."""
    observed = set()
    metrics = None
    points = []
    for line in transcript.splitlines():
        fields = line.split("\t")
        if fields[0] in ("REPLAY", "CHECK-SUMMARY"):
            if metrics is not None:
                observed.add(sample_key(metrics, points))
            metrics = (
                dict(field.split("=", 1) for field in fields[2:])
                if fields[0] == "REPLAY"
                else None
            )
            points = []
        elif fields[0] == "POINT":
            if metrics is None:
                raise ValueError("production point has no replay sample")
            points.append(
                (fields[1], dict(field.split("=", 1) for field in fields[2:]))
            )
    if metrics is not None:
        raise ValueError("key evidence is missing a completed sample")
    if len(observed) > 1:
        raise ValueError(
            "one selector dispatched different production key slots across captures"
        )
    key = next(iter(observed), None)
    if required and key is None:
        raise ValueError("declared keyed operation did not dispatch a key")
    return key


def verify_complete(source: str, operations: dict[str, DispatchedKey]) -> None:
    """Verify one independently selected operation for every slot of the same typed slice."""
    sizes = {item.count for item in operations.values()}
    if len(sizes) != 1:
        raise ValueError(f"{source}: selectors disagree about the declared key count")
    (size,) = sizes
    slots = sorted(item.ordinal for item in operations.values())
    if len(slots) != size or any(
        slot != wanted for wanted, slot in enumerate(slots, 1)
    ):
        raise ValueError(
            f"{source}: expected each of {size} key slots exactly once, observed {slots}"
        )
