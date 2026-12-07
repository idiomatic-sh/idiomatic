# /// script
# requires-python = ">=3.12"
# ///
"""The `tag` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/tag/command.py --help`.

    uv run ci/tag/command.py --dry-run --product asymptote

It prints the exact release tag of that one product, or nothing when the tag already exists.
On GitHub Actions it writes the same value to the tag output.
"""

from __future__ import annotations

import argparse
import os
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
from ci.tag.use_case import PRODUCTS, Refused, Request, UseCase  # noqa: E402


def parse(argv: list[str]) -> argparse.Namespace:
    """The command line's arguments."""
    parser = argparse.ArgumentParser(prog="ci/tag/command.py", description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true", help="print the product’s pending tag without creating it")
    mode.add_argument("--push", action="store_true", help="create the product’s pending tag at the verified commit")
    parser.add_argument("--product", required=True, choices=PRODUCTS)
    return parser.parse_args(argv)


def run(argv: list[str], compose: Callable[[], UseCase]) -> int:
    """Print the new tag. An already published version succeeds with an empty output. A refused request exits 2."""
    arguments = parse(argv)
    try:
        name = compose().run(Request(arguments.product, os.environ.get("GITHUB_SHA", "HEAD"), arguments.push)) or ""
    except Refused as refused:
        print(f"tag: {refused}", file=sys.stderr)
        return 2
    print(name)
    # GitHub Actions reads a step's outputs from the file it names in GITHUB_OUTPUT.
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.write(f"tag={name}\n")
    return 0


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build)


if __name__ == "__main__":
    sys.exit(main())
