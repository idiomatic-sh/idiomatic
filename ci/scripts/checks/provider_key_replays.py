"""Check that independent provider replays dispatch every advertised production key."""

from dataclasses import dataclass


@dataclass(frozen=True)
class DispatchedKey:
    """One-based slot selected in the production KeyedFillItem::KEYS slice."""

    count: int
    ordinal: int


def sample_key(metrics, points):
    """Verify the key and the inclusive interval for one completed production call."""
    fills = [
        (name, data) for name, data in points if name.endswith((".fill", ".fill_key"))
    ]
    dispatches = [
        (name, data) for name, data in points if name.endswith(".key_dispatch")
    ]
    if not dispatches and not any(name.endswith(".fill_key") for name, _ in fills):
        return None
    if len(fills) != 1 or len(dispatches) != 1:
        raise ValueError("expected one keyed component and its own single dispatch")
    parent, interval = fills[0]
    name, counts = dispatches[0]
    if (
        not parent.endswith(".fill_key")
        or interval["calls"] != "1"
        or name != parent.removesuffix(".fill_key") + ".key_dispatch"
    ):
        raise ValueError("key evidence must belong to the selected keyed component")
    if any(interval[clock] != metrics[clock] for clock in ("wall_ns", "thread_cpu_ns")):
        raise ValueError("keyed replay did not time the production call")
    key = DispatchedKey(int(counts["key_count"]), int(counts["key_ordinal"]))
    if counts["calls"] != "1" or not 1 <= key.ordinal <= key.count:
        raise ValueError(f"invalid production key dispatch {key}")
    return key


def dispatched_key(transcript: str) -> DispatchedKey | None:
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
    return next(iter(observed), None)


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
