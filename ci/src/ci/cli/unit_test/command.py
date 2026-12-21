"""Run selected tests and export test reports."""

import argparse
import os

from ci.cli.unit_test import composition
from ci.core.unit_test.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("affected", help="Run affected")
    parser.add_argument("--base")
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--junit", action="store_true")
    parser.add_argument("--files", nargs="+")
    parser.add_argument("extra", nargs=argparse.REMAINDER)
    parser.set_defaults(
        handler=lambda args: composition.build_affected().run(
            requests.Affected(
                args.base,
                args.all,
                args.dry_run,
                args.junit,
                tuple(args.files) if args.files else None,
                tuple(args.extra[1:] if args.extra[:1] == ["--"] else args.extra),
            )
        )
    )
    parser = operations.add_parser("results", help="Run results")
    parser.add_argument("kind", choices=("python", "workspace"))
    parser.add_argument("arguments", nargs=argparse.REMAINDER)
    parser.set_defaults(
        handler=lambda args: composition.build_results().run(requests.Results(args.kind, tuple(args.arguments)))
    )
    parser = operations.add_parser("defaults", help="Run defaults")

    parser.set_defaults(
        handler=lambda args: composition.build_defaults().run(requests.Defaults(os.environ.get("CI_PACKAGES", "")))
    )
    parser = operations.add_parser("suite", help="Run tests from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_tests().run(
            requests.Tests(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
