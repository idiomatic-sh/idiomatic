"""Audit dependencies and repository tooling."""

import argparse

from ci.cli.security import composition
from ci.core.security.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("dependencies", help="Run dependencies")

    parser.set_defaults(handler=lambda args: composition.build_dependencies().run(requests.Dependencies()))
    parser = operations.add_parser("suite", help="Run audit from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_audit().run(
            requests.Audit(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
