"""Check that independent provider replays dispatch every advertised production key."""

from dataclasses import dataclass


@dataclass(frozen=True)
class DispatchedKey:
    """One-based slot selected in the production KeyedFillItem::KEYS slice."""

    count: int
    ordinal: int


def dispatched_key(transcript: str) -> DispatchedKey | None:
    """Read one actual key dispatch per keyed component sample."""
    selected = []
    keyed_points = []
    records = []
    ordinary = False
    completed = 0
    for line in transcript.splitlines():
        fields = line.split("\t")
        if fields[0] == "CHECK-SUMMARY":
            completed += 1
            if keyed_points or records:
                if ordinary or len(keyed_points) != 1 or len(records) != 1:
                    raise ValueError(
                        "expected one keyed component and its own single dispatch"
                    )
                parent, calls = keyed_points[0]
                name, counts = records[0]
                if (
                    calls != "1"
                    or name != parent.removesuffix(".fill_key") + ".key_dispatch"
                ):
                    raise ValueError(
                        "key evidence must belong to the selected keyed component"
                    )
                key = DispatchedKey(
                    int(counts["key_count"]), int(counts["key_ordinal"])
                )
                if counts["calls"] != "1" or not 1 <= key.ordinal <= key.count:
                    raise ValueError(f"invalid production key dispatch {key}")
                selected.append(key)
            keyed_points.clear()
            records.clear()
            ordinary = False
        elif fields[0] == "POINT" and len(fields) >= 3:
            name = fields[1]
            counts = dict(field.split("=", 1) for field in fields[2:])
            if name.endswith(".fill_key"):
                keyed_points.append((name, counts.get("calls")))
            elif name.endswith(".key_dispatch"):
                records.append((name, counts))
            elif name.endswith(".fill"):
                ordinary = True
    if records or keyed_points:
        raise ValueError("key evidence is missing a completed sample")
    if selected and len(selected) != completed:
        raise ValueError("a keyed selector returned a sample without key evidence")
    if len(set(selected)) > 1:
        raise ValueError(
            "one selector dispatched different production key slots across captures"
        )
    return selected[0] if selected else None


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
