"""Plan affected crates and verification suites."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from ci.cli.changed_scope import composition
from ci.core.changed_scope.domain.changes.errors import Refused as ChangesRefused
from ci.core.changed_scope.domain.changes.types import Request as ChangesRequest
from ci.core.changed_scope.domain.suites.errors import Refused as SuitesRefused
from ci.core.changed_scope.inbound.use_cases.changes.interface import (
    UseCasePort as ChangesUseCase,
)
from ci.core.changed_scope.inbound.use_cases.suites.interface import (
    UseCasePort as SuitesUseCase,
)


def configure(parser: argparse.ArgumentParser) -> None:
    jobs = parser.add_subparsers(required=True)
    configure_changes(
        jobs.add_parser(
            "changes",
            help="The request the command line asks for: the event that started the run, a hand run's product (empty otherwise), and the PR's base branch.",
        )
    )
    configure_suites(jobs.add_parser("suites", help="The product selection for the scheduled matrix."))


def configure_changes(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--event", required=True, help="the event that started the run: pull_request, push or workflow_dispatch"
    )
    parser.add_argument("--product", default="", help="optional local dispatch product (defaults to all)")
    parser.add_argument(
        "--base",
        default="",
        help="the pull request's base branch",
    )
    parser.set_defaults(handler=lambda args: run_changes(args, composition.build_changes()))


def parse_changes(arguments: argparse.Namespace) -> ChangesRequest:
    """The request the command line asks for: the event that started the run, a hand run's product (empty otherwise), and the PR's base branch."""
    base = arguments.base or composition.context().revision.base
    return ChangesRequest(arguments.event, arguments.product, base)


def run_changes(argv: argparse.Namespace, job: ChangesUseCase) -> int:
    """Runs `job` as the command line asks and writes what the run checks: 0 when it runs, 2 when the request is refused."""
    try:
        plan = job.run(parse_changes(argv))
    except ChangesRefused as refused:
        print(f"changes: {refused}", file=sys.stderr)
        return 2
    entries = (
        ("products", list(plan.products)),
        ("lint_products", list(plan.lint_products)),
        ("architecture_products", list(plan.architecture_products)),
        ("workspaces", job.workspace_rows(plan)),
        ("msrv", job.msrv_rows(plan)),
        ("release_tests", job.release_test_rows(plan)),
        ("crates", job.crate_rows(plan.crates)),
        ("cross_os", job.crate_rows(plan.cross_os_crates)),
        ("coverage", job.crate_rows(plan.coverage_crates)),
        ("perf_products", list(plan.perf_products)),
        ("skips", list(composition.matrix().jobs(plan.skips))),
    )
    lines = "".join(f"{name}={json.dumps(value, separators=(',', ':'))}\n" for name, value in entries)
    print(lines, end="")
    output = composition.context().output
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.write(lines)
    return 0


def configure_suites(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--product", default="all", help="product directory under projects/ or all")
    parser.set_defaults(handler=lambda args: run_suites(args, composition.build_suites()))


def parse_suites(arguments: argparse.Namespace) -> str:
    """The product selection for the scheduled matrix."""
    return arguments.product


def run_suites(argv: argparse.Namespace, job: SuitesUseCase) -> int:
    """Write the scheduled matrix, or refuse before writing any output."""
    try:
        product = parse_suites(argv)
        matrices = {
            "rows": composition.matrix().suites(job.suite_rows(product)),
            "cross_os": job.cross_os_rows(product),
        }
    except SuitesRefused as refused:
        print(f"groups: {refused}", file=sys.stderr)
        return 2
    print(json.dumps(matrices, separators=(",", ":")))
    output = composition.context().output
    if output:
        with Path(output).open("a", encoding="utf-8") as file:
            file.writelines(f"{name}={json.dumps(rows, separators=(',', ':'))}\n" for name, rows in matrices.items())
    return 0
