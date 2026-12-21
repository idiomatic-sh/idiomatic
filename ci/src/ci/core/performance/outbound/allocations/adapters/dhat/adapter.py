"""Convert complete, unique DHAT observations from libtest into Asymptote BMF."""

from __future__ import annotations

import json
import sys

from ci.core.performance.domain.requests.types import Allocations

from ...errors import AllocationsError
from ...interface import AllocationsOutboundPort

MEASURES = {"total-blocks", "max-bytes"}


def report(lines, marker, count):
    """Require both heap counters from one observation for every benchmark."""
    result = {}
    for line in lines:
        tag, *fields = line.rstrip("\r\n").split("\t")
        if tag != marker:
            continue
        if not fields or not fields[0].strip() or fields[0] != fields[0].strip():
            raise ValueError("missing DHAT benchmark name")
        name, *counters = fields
        if name in result:
            raise ValueError(f"duplicate DHAT benchmark {name}")
        metrics = {}
        for counter in counters:
            key, _, value = counter.partition("=")
            if key in metrics:
                raise ValueError(f"duplicate DHAT counter {name}/{key}")
            if key not in MEASURES or not value.isascii() or not value.isdecimal():
                raise ValueError(f"invalid DHAT counter {name}/{counter}")
            metrics[key] = {"value": int(value)}
        if missing := MEASURES - metrics.keys():
            raise ValueError(f"{name} missing DHAT counters {sorted(missing)}")
        result[name] = metrics
    if count < 1 or len(result) != count:
        raise ValueError(f"expected {count} DHAT benchmarks, got {len(result)}")
    return result


class DhatAdapter(AllocationsOutboundPort):
    def run(self, request: Allocations) -> int:
        try:
            try:
                result = report(sys.stdin, request.marker, request.count)
            except ValueError as error:
                sys.exit(str(error))
            print(json.dumps(result, sort_keys=True, indent=2))

            return 0
        except OSError as error:
            raise AllocationsError("Could not run allocations") from error
