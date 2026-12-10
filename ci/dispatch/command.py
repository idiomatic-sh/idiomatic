# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The `dispatch` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/dispatch/command.py --help`.

    uv run ci/dispatch/command.py --products='["ryo","tastemaker"]' --commit=<sha>
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

if not __package__:
    # Run as a script: the repository root is the import root, as it is for
    # `python -m ci.dispatch.command` and for pytest.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from ci.dispatch import composition  # noqa: E402
from ci.dispatch.use_case import Refused, Request, UseCase  # noqa: E402


def parse_products(raw: str) -> tuple[str, ...]:
    """Parses `--products` from either a JSON array (`["ryo","tastemaker"]`) or a comma-separated list (`ryo,tastemaker`)."""
    stripped = raw.strip()
    if not stripped:
        return ()
    if stripped.startswith("["):
        loaded = json.loads(stripped)
        if not isinstance(loaded, list) or not all(isinstance(item, str) for item in loaded):
            raise Refused(f"invalid products JSON array: {raw!r}")
        return tuple(loaded)
    return tuple(item.strip() for item in stripped.split(",") if item.strip())


def parse(argv: list[str]) -> Request:
    """The request the command line asks for."""
    parser = argparse.ArgumentParser(prog="ci/dispatch/command.py", description=__doc__.splitlines()[0])
    parser.add_argument("--products", required=True, help="tagged products as a JSON array or comma-separated list")
    parser.add_argument("--commit", required=True, help="the commit SHA the release tags point to")
    arguments = parser.parse_args(argv)
    return Request(products=parse_products(arguments.products), commit=arguments.commit)


def run(argv: list[str], job: UseCase) -> int:
    """Runs `job` as the command line asks: 0 when every release run passes, 1 when a step fails, 2 when refused."""
    try:
        return job.run(parse(argv))
    except Refused as refused:
        print(f"dispatch: {refused}", file=sys.stderr)
        return 2
    except RuntimeError as failed:
        print(f"::error::{failed}", file=sys.stderr)
        return 1


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build())


if __name__ == "__main__":
    sys.exit(main())
