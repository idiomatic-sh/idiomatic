from __future__ import annotations

import typing
from dataclasses import dataclass

if typing.TYPE_CHECKING:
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

    def execute(self, request: Request) -> str:
        """Return the proposed tag, creating it only after the product's gate succeeds."""
        product = request.product
        validate(product)
        name = propose(request, self.manifest.version(product, request.revision))
        if self.tags.exists(name):
            raise Refused(f"{name} already exists. Dispatch the release on that tag to retry.")
        if request.push:
            try:
                verified = self.verification.products(request.revision, require_tip=True)
            except ValueError as error:
                raise Refused(f"invalid verification evidence: {error}") from error
            if not (required_verified_products(product) <= verified):
                raise Refused(f"no successful verification gate verified {product} at the main tip")
            self.tags.create(name, request.revision)
        return name
