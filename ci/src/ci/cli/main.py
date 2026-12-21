"""Dispatch local CI commands."""

from __future__ import annotations

from argparse import ArgumentParser
from collections.abc import Sequence
from importlib import import_module
from pkgutil import iter_modules

from ci import cli


def main(argv: Sequence[str] | None = None) -> int:
    parser = ArgumentParser(prog="ci", description="Run a CI feature locally.")
    features = sorted(module.name for module in iter_modules(cli.__path__) if module.ispkg)
    if not features:
        parser.epilog = "No features registered."
        parser.parse_args(argv)
        parser.print_help()
        return 0

    commands = parser.add_subparsers(title="features", metavar="FEATURE", required=True)
    for name in features:
        command = import_module(f"ci.cli.{name}.command")
        help_text = command.__doc__.replace("%", "%%") if command.__doc__ else None
        command.configure(commands.add_parser(name, help=help_text))

    args = parser.parse_args(argv)
    try:
        status = args.handler(args)
        return 128 - status if status < 0 else status
    except RuntimeError as error:
        parser.exit(1, f"ci: {error}\n")
    except ValueError as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
