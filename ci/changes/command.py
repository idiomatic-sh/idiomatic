# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The `changes` job's command: parses its command line, composes the job and runs it.

It runs the same on a laptop and in CI: `uv run ci/changes/command.py --help`.

    uv run ci/changes/command.py --event=pull_request --base=origin/main --head=HEAD
    uv run ci/changes/command.py --event=workflow_dispatch --product=tastemaker

Read the rows of the current PR locally, including their package root, group names and runner:

    python3 ci/changes/command.py --event=pull_request --base=origin/main --head=HEAD | sed -n 's/^rows=//p' | jq -r '.[] | [.root,.groups,.runner] | @tsv'

Each row runs a declared Asymptote group at its root. Independent main-push releases are
separate pipeline entries. An entry has a dependent only when its release needs the first
project to publish. GitHub Actions reads the same plan through the step outputs.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

if not __package__:
    # Run as a script: the repository root is the import root, as it is for
    # `python -m ci.changes.command` and for pytest.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from ci.changes import composition  # noqa: E402
from ci.changes.use_case import Refused, Request, UseCase
from ci.tag.use_case import PRODUCTS  # noqa: E402  # noqa: E402


def parse(argv: list[str]) -> Request:
    """The request the command line asks for: the event that started the run, and a hand run's product (empty otherwise)."""
    parser = argparse.ArgumentParser(prog="ci/changes/command.py", description=__doc__.splitlines()[0])
    parser.add_argument("--event", required=True, help="the event that started the run: pull_request, push or workflow_dispatch")
    parser.add_argument("--product", default="", help="a hand run's product, a directory under crates/")
    parser.add_argument("--base", default="", help="PR base commit or push before SHA")
    parser.add_argument("--head", default="", help="PR head commit or push after SHA")
    arguments = parser.parse_args(argv)
    return Request(arguments.event, arguments.product, arguments.base, arguments.head)


def run(argv: list[str], job: UseCase) -> int:
    """Runs `job` as the command line asks and writes what the run checks: 0 when it runs, 2 when the request is refused."""
    try:
        request = parse(argv)
        plan = job.run(request)
    except Refused as refused:
        print(f"changes: {refused}", file=sys.stderr)
        return 2
    outputs = {
        "products": plan.products,
        "rows": plan.rows,
        "pipelines": plan.pipelines,
        "skips": plan.skips,
        "repository-groups": "repository,repository-check",
        "message-group": "pull-request",
        "root-workspaces": "\n".join(f"crates/{name} -> ../../target" for name in PRODUCTS),
    }
    lines = "".join(f"{name}={json.dumps(value, separators=(',', ':'))}\n" for name, value in outputs.items())
    print(lines, end="")
    # GitHub Actions reads a step's outputs from the file it names in GITHUB_OUTPUT.
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.write(lines)
    return 0


def main() -> int:
    """The entry: the job with its real adapters."""
    return run(sys.argv[1:], composition.build())


if __name__ == "__main__":
    sys.exit(main())
