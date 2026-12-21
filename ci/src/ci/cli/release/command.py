"""Tag, dispatch and publish verified products."""

from __future__ import annotations

import argparse
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path

from ci.cli.release import composition
from ci.core.release.domain.dispatch.errors import Refused as DispatchRefused
from ci.core.release.domain.dispatch.types import Request as DispatchRequest
from ci.core.release.domain.publish.errors import Refused as PublishRefused
from ci.core.release.domain.publish.types import Request as PublishRequest
from ci.core.release.domain.tag.errors import Refused as TagRefused
from ci.core.release.domain.tag.types import Request as TagRequest
from ci.core.release.inbound.use_cases.dispatch.interface import (
    UseCasePort as DispatchUseCase,
)
from ci.core.release.inbound.use_cases.publish.interface import (
    UseCasePort as PublishUseCase,
)
from ci.core.release.inbound.use_cases.tag.interface import UseCasePort as TagUseCase


def configure(parser: argparse.ArgumentParser) -> None:
    jobs = parser.add_subparsers(required=True)
    configure_tag(jobs.add_parser("tag", help="Propose or create a verified tag"))
    configure_dispatch(jobs.add_parser("dispatch", help="Start the release at a verified tag and wait for it"))
    configure_publish(jobs.add_parser("publish", help="Validate and publish the built artifacts"))


def configure_tag(parser: argparse.ArgumentParser) -> None:
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true", help="print the proposed tag")
    mode.add_argument("--push", action="store_true", help="verify main and create the tag")
    parser.add_argument("--product", required=True, help="the product to release")
    parser.set_defaults(handler=lambda args: run_tag(args, composition.build_tag))


def run_tag(arguments: argparse.Namespace, compose: Callable[[], TagUseCase]) -> int:
    """Print the tag on success and return 2 for a refused request."""
    try:
        released = compose().run(TagRequest("HEAD", arguments.product, arguments.push))
    except TagRefused as refused:
        print(f"tag: {refused}", file=sys.stderr)
        return 2
    print(released)
    return 0


def configure_dispatch(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--product", required=True, help="the tagged product")
    parser.add_argument("--commit", required=True, help="the commit SHA the release tags point to")
    parser.set_defaults(handler=lambda args: run_dispatch(args, composition.build_dispatch()))


def parse_dispatch(arguments: argparse.Namespace) -> DispatchRequest:
    """The request the command line asks for."""
    return DispatchRequest(product=arguments.product, commit=arguments.commit)


def run_dispatch(argv: argparse.Namespace, job: DispatchUseCase) -> int:
    """Runs `job` as the command line asks: 0 when every release run passes, 1 when a step fails, 2 when refused."""
    try:
        return job.run(parse_dispatch(argv))
    except DispatchRefused as refused:
        print(f"dispatch: {refused}", file=sys.stderr)
        return 2
    except RuntimeError as failed:
        print(f"::error::{failed}", file=sys.stderr)
        return 1


def configure_publish(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--dist", type=Path, required=True, help="the directory of the build job's artifacts: a directory per target"
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--dry-run", action="store_true", help="hand every package to its registry's dry run; upload nothing"
    )
    mode.add_argument("--publish", action="store_true", help="upload, after the dry run passes (maintainers only)")
    parser.add_argument(
        "--product", action="append", default=[], help="a product to release (default: every shipped one)"
    )
    parser.set_defaults(handler=lambda args: run_publish(args, composition.build_publish))


def run_publish(arguments: argparse.Namespace, compose: Callable[[Path], PublishUseCase]) -> int:
    """Runs the job `compose` makes over the artifacts the command line names: 0 when it passes,
    1 when a step fails, 2 when the request is refused."""
    with tempfile.TemporaryDirectory(prefix="release-") as scratch:
        try:
            request = PublishRequest(
                tuple(arguments.product), arguments.dry_run, Path(scratch), composition.context().revision.reference
            )
            return compose(arguments.dist.resolve()).run(request)
        except PublishRefused as refused:
            print(f"release: {refused}", file=sys.stderr)
            return 2
