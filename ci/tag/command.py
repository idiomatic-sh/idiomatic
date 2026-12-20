# /// script
# requires-python = ">=3.12"
# ///
"""The `tag` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/tag/command.py --help`.

    uv run ci/tag/command.py --dry-run --product=ryo
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Callable

if not __package__:
    # Run as a script: the repository root is the import root, as it is for
    # `python -m ci.tag.command` and for pytest.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from ci.tag import composition  # noqa: E402
from ci.tag.use_case import Refused, Request, UseCase  # noqa: E402


def parse(argv: list[str]) -> argparse.Namespace:
    """The command line's arguments."""
    parser = argparse.ArgumentParser(prog="ci/tag/command.py", description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true", help="print the proposed tag")
    mode.add_argument("--push", action="store_true", help="verify main and create the tag")
    parser.add_argument("--product", required=True, help="the product to release")
    return parser.parse_args(argv)


def run(argv: list[str], compose: Callable[[], UseCase]) -> int:
    """Print the tag on success and return 2 for a refused request."""
    arguments = parse(argv)
    try:
        released = compose().run(Request("HEAD", arguments.product, arguments.push))
    except Refused as refused:
        print(f"tag: {refused}", file=sys.stderr)
        return 2
    print(released)
    return 0


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build)


if __name__ == "__main__":
    sys.exit(main())
