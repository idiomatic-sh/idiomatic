"""Exercise fuzz targets with a rolling corpus."""

import argparse
import os

from ci.cli.fuzz import composition
from ci.core.fuzz.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("corpus", help="Run corpus")
    parser.add_argument(
        "--seconds", type=int, default=os.environ.get("FUZZ_SECONDS", "120"), help="time budget per target"
    )
    parser.set_defaults(handler=lambda args: composition.build_corpus().run(requests.Corpus(args.seconds)))
    parser = operations.add_parser("suite", help="Run campaign from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_campaign().run(
            requests.Campaign(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
