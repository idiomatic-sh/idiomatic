from __future__ import annotations

from ci.core.release.domain.publish.types import Product
from ci.core.release.outbound.manifest.interface import ManifestOutboundPort

HOST = "aarch64-unknown-linux-gnu"
TARGETS = ("aarch64-apple-darwin", HOST, "x86_64-unknown-linux-gnu")


def make_product(name: str) -> Product:
    return Product(name, f"idiomatic-sh-{name}", "0.1.0", "MIT", "https://example.invalid/repo", False, name, TARGETS)


class FakeManifest(ManifestOutboundPort):
    def __init__(self, shipped: tuple[str, ...] = ("alpha", "beta"), host: str = HOST) -> None:
        self.names = shipped
        self.machine = host

    def shipped(self) -> tuple[str, ...]:
        return self.names

    def read(self, product: str) -> Product:
        return make_product(product)

    def host(self) -> str:
        return self.machine
