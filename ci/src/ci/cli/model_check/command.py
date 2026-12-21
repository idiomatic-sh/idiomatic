"""Verify bounded proofs."""

import argparse

from ci.cli.model_check import composition
from ci.core.model_check.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("proofs", help="Run proofs")

    parser.set_defaults(handler=lambda args: composition.build_proofs().run(requests.Proofs()))
    parser = operations.add_parser("suite", help="Run verification from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_verification().run(
            requests.Verification(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
