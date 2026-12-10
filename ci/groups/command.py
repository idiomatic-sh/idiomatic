# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The `groups` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/groups/command.py --help`.

    uv run ci/groups/command.py --product asymptote --groups lint,check,memory
    uv run ci/groups/command.py --product asymptote --rows
    uv run ci/groups/command.py --nightly-rows
    uv run ci/groups/command.py --nightly-rows --product ryo

With `--groups` it prints, comma separated, the groups of the list that the product's tools declare, and on GitHub Actions
writes them as the step's `groups` output, which the job's one `asymptote check` call names. With `--rows` it prints, as JSON,
the rows of a hand release's check the product runs, and writes them as the step's `rows` output. With `--nightly-rows` it
prints, as JSON, the full nightly matrix for all products (or the one `--product` names) and writes `rows`.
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
from ci.groups.use_case import Refused, Request, UseCase  # noqa: E402


def parse(argv: list[str]) -> tuple[str, Request | str]:
    """The mode and payload the command line asks for."""
    parser = argparse.ArgumentParser(prog="ci/groups/command.py", description=__doc__.splitlines()[0])
    parser.add_argument("--product", default="", help="the product, a directory under projects/")
    asked = parser.add_mutually_exclusive_group(required=True)
    asked.add_argument("--groups", help="the groups the job asks of every product, comma separated")
    asked.add_argument("--rows", action="store_true", help="the rows of a hand release's check the product runs")
    asked.add_argument("--nightly-rows", action="store_true", help="the rows of the nightly workflow")
    arguments = parser.parse_args(argv)
    if arguments.nightly_rows:
        return ("nightly_rows", arguments.product)
    if not arguments.product:
        parser.error("--product is required with --groups or --rows")
    if arguments.rows:
        return ("rows", arguments.product)
    return ("groups", Request(arguments.product, tuple(arguments.groups.split(","))))


def run(argv: list[str], job: UseCase) -> int:
    """Runs `job` as the command line asks and writes what it keeps: 0 when it runs, 2 when the request is refused."""
    mode, payload = parse(argv)
    try:
        if mode == "groups":
            assert isinstance(payload, Request)
            name, kept = "groups", ",".join(job.run(payload))
        elif mode == "rows":
            assert isinstance(payload, str)
            name, kept = "rows", json.dumps(list(job.rows(payload)), separators=(",", ":"))
        else:
            assert isinstance(payload, str)
            name, kept = "rows", json.dumps(list(job.nightly_rows(payload)), separators=(",", ":"))
    except Refused as refused:
        print(f"groups: {refused}", file=sys.stderr)
        return 2
    print(kept)
    # GitHub Actions reads a step's outputs from the file it names in GITHUB_OUTPUT.
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.write(f"{name}={kept}\n")
    return 0


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build())


if __name__ == "__main__":
    sys.exit(main())
