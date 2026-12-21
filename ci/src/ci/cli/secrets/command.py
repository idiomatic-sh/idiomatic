"""Scan the working tree or complete commit history."""

import argparse

from ci.cli.secrets import composition
from ci.core.secrets.domain.requests import types as requests


def configure(parser: argparse.ArgumentParser) -> None:
    operations = parser.add_subparsers(required=True)
    parser = operations.add_parser("scan", help="Run scan")
    parser.add_argument("--history", action="store_true")
    parser.set_defaults(handler=lambda args: composition.build_scan().run(requests.Scan(args.history)))
