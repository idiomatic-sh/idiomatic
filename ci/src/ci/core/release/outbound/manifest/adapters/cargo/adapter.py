"""The `manifest` step done through cargo: Cargo's metadata and npm's platform packages."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

from ci.core.release.domain.publish.service import publishable_to_registry
from ci.core.release.domain.publish.types import Product
from ci.core.release.outbound.manifest.interface import ManifestOutboundPort as Manifest
from ci.kernel.products.domain.types import STANDALONE_CRATES, manifest_directory

# A command line ships its tested binary. An SDK ships its workspace libraries.
SHIPPED = "cli/tests/smoke.rs"
SDK = "crates/sdk/Cargo.toml"
SHIPPED_PATHS = (SHIPPED, SDK)
PLATFORMS = "distribution/npm/platforms"


def cli_package(metadata: dict) -> dict:
    """The command line package of a product's Cargo metadata: the one that declares the
    `smoke` test target."""
    found = [
        package
        for package in metadata["packages"]
        if any(target["name"] == "smoke" and "test" in target["kind"] for target in package["targets"])
    ]
    if len(found) != 1:
        raise ValueError(f"expected one package with a `smoke` test target, found {len(found)}")
    return found[0]


def platform_names(platforms: Path) -> list[str]:
    """The targets npm ships to: the directory names under a product's npm platforms, sorted."""
    return sorted(path.name for path in platforms.iterdir() if path.is_dir())


class CargoAdapter(Manifest):
    """Read the shipping crate from Cargo and the CLI targets from npm platform packages."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def shipped(self) -> tuple[str, ...]:
        products = self.root / "projects"
        found = {
            path.relative_to(products).parts[0] for pattern in SHIPPED_PATHS for path in products.glob(f"*/{pattern}")
        }
        found.update(
            name for name, crate in STANDALONE_CRATES.items() if (self.root / crate.directory / "Cargo.toml").is_file()
        )
        return tuple(sorted(found))

    def read(self, product: str) -> Product:
        directory = self.root / manifest_directory(product)
        metadata = json.loads(
            subprocess.run(
                ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
                cwd=directory,
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8",
            ).stdout
        )
        if product in STANDALONE_CRATES:
            manifest = (directory / "Cargo.toml").resolve()
            (package,) = [entry for entry in metadata["packages"] if Path(entry["manifest_path"]) == manifest]
            command = None
            targets = []
        else:
            sdk = directory / SDK
            if sdk.is_file() and not (directory / SHIPPED).is_file():
                (package,) = [entry for entry in metadata["packages"] if Path(entry["manifest_path"]) == sdk.resolve()]
                command = None
                targets = []
            else:
                package = cli_package(metadata)
                (command,) = [target["name"] for target in package["targets"] if "bin" in target["kind"]]
                platforms = directory / PLATFORMS
                targets = platform_names(platforms) if platforms.is_dir() else []
                if not targets:
                    raise ValueError(f"{product}: no distribution targets")
        return Product(
            name=product,
            package=package["name"],
            version=package["version"],
            license=package["license"],
            repository=package["repository"],
            publishable=publishable_to_registry(package.get("publish"), "crates-io"),
            command=command,
            targets=tuple(sorted(targets)),
            reports_providers=command == "tm",
        )

    def host(self) -> str:
        said = subprocess.run(
            ["rustc", "-vV"], cwd=self.root, check=True, capture_output=True, text=True, encoding="utf-8"
        ).stdout
        (host,) = [line.removeprefix("host: ") for line in said.splitlines() if line.startswith("host: ")]
        return host
