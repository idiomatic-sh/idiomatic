"""Enforce diagnostics, feature combinations and commit conventions."""

import argparse
import os

from ci.cli.lint_code import composition
from ci.core.lint_code.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("diagnostics", help="Run diagnostics")
    parser.add_argument("--self-test", action="store_true")
    parser.set_defaults(handler=lambda args: composition.build_diagnostics().run(requests.Diagnostics(args.self_test)))
    parser = operations.add_parser("messages", help="Run messages")
    parser.add_argument("event", nargs="?", default=composition.context().event)
    parser.set_defaults(handler=lambda args: composition.build_messages().run(requests.Messages(args.event)))
    parser = operations.add_parser("targets", help="Run targets")
    parser.add_argument("mode", choices=("all", "features"))
    parser.set_defaults(
        handler=lambda args: composition.build_targets().run(
            requests.Targets(args.mode, os.environ.get("CI_PACKAGES", ""))
        )
    )
    parser = operations.add_parser("suite", help="Run quality from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_quality().run(
            requests.Quality(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
