"""Verify repository structure and public API compatibility."""

import argparse

from ci.cli.lint_architecture import composition
from ci.core.lint_architecture.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("compatibility", help="Run compatibility")

    parser.set_defaults(handler=lambda args: composition.build_compatibility().run(requests.Compatibility()))
    parser = operations.add_parser("suite", help="Run standards from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_standards().run(
            requests.Standards(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
