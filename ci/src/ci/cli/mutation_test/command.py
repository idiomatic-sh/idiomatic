"""Run a declared mutation shard."""

import argparse

from ci.cli.mutation_test import composition
from ci.core.mutation_test.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("suite", help="Run mutations from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_mutations().run(
            requests.Mutations(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )

    parser = operations.add_parser("campaign", help="Mutate selected packages, optionally in one shard")
    parser.add_argument("--package", action="append", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--in-place", action="store_true")
    parser.add_argument("--shard")
    parser.set_defaults(
        handler=lambda args: composition.build_campaign().run(
            requests.Campaign(tuple(args.package), args.output, args.in_place, args.shard)
        )
    )
