from __future__ import annotations

import typing
from dataclasses import dataclass

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.registry.interface import (
        RegistryOutboundPort as Registry,
    )
    from ci.core.release.outbound.tags.interface import TagsOutboundPort as Tags
    from ci.core.release.outbound.verification.interface import (
        VerificationOutboundPort as Verification,
    )
    from ci.core.release.outbound.versions.interface import (
        VersionsOutboundPort as Manifest,
    )
from ci.core.release.domain.tag.errors import Refused
from ci.core.release.domain.tag.service import propose, validate
from ci.core.release.domain.tag.types import Request
from ci.kernel.products.domain.types import required_verified_products


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    verification: Verification
    manifest: Manifest
    tags: Tags
    registry: Registry

    def execute(self, request: Request) -> str:
        """Return the proposed tag, creating it only after verification and package registry collision checks pass."""
        product = request.product
        validate(product)
        version = self.manifest.version(product, request.revision)
        name = propose(request, version)
        if self.tags.exists(name):
            raise Refused(f"{name} already exists. Dispatch the release on that tag to retry.")
        if request.push:
            try:
                verified = self.verification.products(request.revision, require_tip=True)
            except ValueError as error:
                raise Refused(f"invalid verification evidence: {error}") from error
            if not (required_verified_products(product) <= verified):
                raise Refused(f"no successful verification gate verified {product} at the main tip")
            if version is None:
                raise Refused(f"no workspace version for {product} at {request.revision}")
            collisions = self.registry.published_crates(product, request.revision, version)
            if collisions:
                listing = ", ".join(f"{crate.name} {crate.version}" for crate in collisions)
                raise Refused(
                    f"the package registry already has {product} version {version} published for: {listing}. "
                    "Bump the workspace version before tagging."
                )
            try:
                verified_now = self.verification.products(request.revision, require_tip=True)
            except ValueError as error:
                raise Refused(f"invalid verification evidence: {error}") from error
            if not (required_verified_products(product) <= verified_now):
                raise Refused(f"main tip advanced or verification no longer holds for {product}")
            self.tags.create(name, request.revision)
        return name
