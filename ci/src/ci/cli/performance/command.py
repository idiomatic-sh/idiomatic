"""Compare timings, run benches and report allocations."""

import argparse
import os
from pathlib import Path

from ci.cli.performance import composition
from ci.core.performance.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("timings", help="Run timings")
    refs = parser.add_mutually_exclusive_group()
    refs.add_argument("--base")
    refs.add_argument("--reference", type=Path)
    parser.add_argument("--package")
    parser.add_argument("--case")
    parser.add_argument("--target-root", type=Path)
    parser.set_defaults(
        handler=lambda args: composition.build_timings().run(
            requests.Timings(args.base, args.reference, args.package, args.case, args.target_root)
        )
    )
    parser = operations.add_parser("allocations", help="Run allocations")
    parser.add_argument("--marker", required=True)
    parser.add_argument("--count", type=int, required=True)
    parser.set_defaults(
        handler=lambda args: composition.build_allocations().run(requests.Allocations(args.marker, args.count))
    )
    parser = operations.add_parser("benches", help="Run benches")

    parser.set_defaults(
        handler=lambda args: composition.build_benches().run(requests.Benches(os.environ.get("CI_PACKAGES", "")))
    )
    parser = operations.add_parser("suite", help="Run benchmarks from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_benchmarks().run(
            requests.Benchmarks(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
