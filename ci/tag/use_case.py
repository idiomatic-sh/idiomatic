"""Create the requested product's missing version tag at a verified main commit."""

from __future__ import annotations

import dataclasses
import typing

if typing.TYPE_CHECKING:
    from ci.release.verification.interface import Verification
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
    """One product at a single revision."""

    revision: str
    product: str
    push: bool


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, verification: Verification, manifest: Manifest, tags: Tags) -> None:
        self.verification = verification
        self.manifest = manifest
        self.tags = tags

    def run(self, request: Request) -> str:
        """Return the proposed tag, creating it only after the product's gate succeeds."""
        product = request.product
        if product not in PRODUCTS:
            raise Refused(f"unknown product {product!r}")
        version = self.manifest.version(product, request.revision)
        if not version:
            raise Refused(f"projects/{product}/Cargo.toml declares no workspace version at {request.revision}")
        name = tag(product, version)
        if self.tags.exists(name):
            raise Refused(f"{name} already exists. Dispatch release.yml on that tag to retry.")
        if request.push:
            try:
                verified = self.verification.products(request.revision, require_tip=True)
            except ValueError as error:
                raise Refused(f"invalid verification evidence: {error}") from error
            if product not in verified:
                raise Refused(f"no successful check.yml gate verified {product} at the main tip")
            self.tags.create(name, request.revision)
        return name
