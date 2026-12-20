# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The `groups` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/groups/command.py --help`.

    uv run ci/groups/command.py --nightly-rows
    uv run ci/groups/command.py --nightly-rows --product ryo

It prints, as JSON, the full nightly matrix for all products (or the one `--product` names) and writes `rows`.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

if not __package__:
    # Run as a script: the repository root is the import root, as it is for
    # `python -m ci.groups.command` and for pytest.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from ci.groups import composition  # noqa: E402
from ci.groups.use_case import Refused, UseCase  # noqa: E402


def parse(argv: list[str]) -> str:
    """The product selection for the nightly matrix."""
    parser = argparse.ArgumentParser(prog="ci/groups/command.py", description=__doc__.splitlines()[0])
    parser.add_argument("--product", default="all", help="product directory under projects/ or all")
    parser.add_argument("--nightly-rows", required=True, action="store_true", help="emit the nightly matrix")
    return parser.parse_args(argv).product


def run(argv: list[str], job: UseCase) -> int:
    """Write the nightly matrix, or refuse before writing any output."""
    try:
        kept = json.dumps(job.nightly_rows(parse(argv)), separators=(",", ":"))
    except Refused as refused:
        print(f"groups: {refused}", file=sys.stderr)
        return 2
    print(kept)
    # GitHub Actions reads a step's outputs from the file it names in GITHUB_OUTPUT.
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.write(f"rows={kept}\n")
    return 0


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build())


if __name__ == "__main__":
    sys.exit(main())
