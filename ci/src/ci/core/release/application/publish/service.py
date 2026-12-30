from __future__ import annotations

import typing
from dataclasses import dataclass

from ci.core.release.domain.publish.service import verified_product

if typing.TYPE_CHECKING:
    from collections.abc import Mapping

    from ci.core.release.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.release.outbound.verification.interface import (
        VerificationOutboundPort as Verification,
    )
from ci.core.release.application.publish.types import Registry
from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import SHARED, Artifact, Product, Request
from ci.kernel.products.domain.types import required_verified_products


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    verification: Verification
    manifest: Manifest
    registries: Mapping[str, Registry]

    def execute(self, request: Request) -> int:
        """Builds, smokes and publishes every product's packages, for every target it plans:
        0 when every step passes; a failing step raises."""
        products = [self.manifest.read(name) for name in request.products or self.manifest.shipped()]
        if not products:
            raise Refused("no product ships")
        if not request.dry_run:
            product = verified_product(products, request.ref)
            try:
                verified = self.verification.products("HEAD")
            except ValueError as error:
                raise Refused(f"invalid verification evidence: {error}") from error
            if not (required_verified_products(product.name) <= verified):
                raise Refused(
                    f"no successful verification gate on main or its merged PR verified {product.name} at HEAD"
                )
        host = self.manifest.host()
        built: list[tuple[Registry, Product, Artifact]] = []
        for name, registry in self.registries.items():
            for product in products:
                if product.command is None and name != "source":
                    continue
                directory = request.scratch / name / product.name
                artifacts = [
                    artifact
                    for scope in (*product.targets, SHARED)
                    for artifact in registry.build.build(product, scope, directory / scope)
                ]
                runnable = [each for each in artifacts if each.scope in (SHARED, host)]
                if registry.smoke is not None and runnable:
                    registry.smoke.smoke(product, runnable, directory)
                built += [(registry, product, artifact) for artifact in artifacts]
        for registry, product, artifact in built:
            if registry.publish is not None:
                registry.publish.publish(product, artifact, True)
        if not request.dry_run:
            for registry, product, artifact in built:
                if registry.publish is not None:
                    registry.publish.publish(product, artifact, False)
        return 0
