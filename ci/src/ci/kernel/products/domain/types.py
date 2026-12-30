"""Product identities shared by change selection, compatibility and releases."""

from dataclasses import dataclass

ARCHITECTURE_PRODUCT = "tastemaker"
PRODUCTS = ("ryo", ARCHITECTURE_PRODUCT, "asymptote")


@dataclass(frozen=True, slots=True)
class StandaloneCrate:
    """A publishable standalone crate outside `projects/` that ships through `release.yml`."""

    directory: str
    package: str
    verified_products: tuple[str, ...]


STANDALONE_CRATES: dict[str, StandaloneCrate] = {
    "instrumentation": StandaloneCrate(
        directory="tools/perf/instrumentation/interface",
        package="idiomatic-instrumentation",
        verified_products=("ryo",),
    ),
}
RELEASE_PRODUCTS = (*PRODUCTS, *STANDALONE_CRATES)


def tag(product: str, version: str) -> str:
    """The release tag for this product version."""
    return f"idiomatic-sh-{product}-v{version}"


def manifest_directory(product: str) -> str:
    """The repository-relative directory holding `product`'s Cargo manifest."""
    if product in STANDALONE_CRATES:
        return STANDALONE_CRATES[product].directory
    return f"projects/{product}"


def expected_package(product: str, command: str | None) -> str:
    """The Cargo package name that `product`'s release tag authorizes."""
    if product in STANDALONE_CRATES:
        return STANDALONE_CRATES[product].package
    suffix = "-sdk" if command is None else ""
    return f"idiomatic-sh-{product}{suffix}"


def required_verified_products(product: str) -> frozenset[str]:
    """The `check.yml` verified products required before tagging or publishing `product`."""
    if product in STANDALONE_CRATES:
        return frozenset(STANDALONE_CRATES[product].verified_products)
    return frozenset((product,))
