"""Exercise behavior scenarios and platform suites."""

import argparse
import os

from ci.cli.acceptance_test import composition
from ci.core.acceptance_test.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("scenarios", help="Run scenarios")

    parser.set_defaults(
        handler=lambda args: composition.build_scenarios().run(requests.Scenarios(os.environ.get("CI_PACKAGES", "")))
    )
    parser = operations.add_parser("suite", help="Run platform from the workspace manifest")
    parser.add_argument("--root", default=".")
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--timings", action="store_true")
    parser.add_argument("--diff")
    selector = parser.add_mutually_exclusive_group(required=True)
    selector.add_argument("--groups")
    selector.add_argument("--tool")
    parser.set_defaults(
        handler=lambda args: composition.build_platform().run(
            requests.Platform(
                args.root, args.tool or args.groups, args.tool is not None, args.hosted, args.timings, args.diff
            )
        )
    )
