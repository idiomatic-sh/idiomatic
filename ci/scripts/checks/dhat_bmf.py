"""Convert complete, unique DHAT observations from libtest into Asymptote BMF."""

import argparse
import json
import sys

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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--marker", required=True)
    parser.add_argument("--count", type=int, required=True)
    args = parser.parse_args()
    try:
        result = report(sys.stdin, args.marker, args.count)
    except ValueError as error:
        sys.exit(str(error))
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
