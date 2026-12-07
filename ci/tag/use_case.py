"""Tag the verified revision of one product when its version is still unreleased."""

from __future__ import annotations

import dataclasses
import typing

if typing.TYPE_CHECKING:
    from ci.tag.manifest.interface import Manifest
    from ci.tag.tags.interface import Tags

# The products, each a workspace under `projects/<product>` released on its own.
PRODUCTS = ("ryo", "tastemaker", "asymptote")


def tag(product: str, version: str) -> str:
    """A product's release tag, the one its GitHub Release and cargo-binstall name."""
    return f"idiomatic-sh-{product}-v{version}"


class Refused(Exception):
    """A request the job cannot run, said before any tag is created."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to do: the verified product and commit, and whether to create the tag."""

    product: str
    revision: str
    push: bool


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, manifest: Manifest, tags: Tags) -> None:
        self.manifest = manifest
        self.tags = tags

    def run(self, request: Request) -> str | None:
        """Return the exact new tag, or None if the verified product's version was already tagged."""
        if request.product not in PRODUCTS:
            raise Refused(f"unknown product: {request.product}")
        version = self.manifest.version(request.product, request.revision)
        if version is None:
            raise Refused(f"projects/{request.product}/Cargo.toml declares no workspace version at {request.revision}")
        name = tag(request.product, version)
        if self.tags.exists(name):
            return None
        if request.push:
            self.tags.create(name, request.revision)
        return name
