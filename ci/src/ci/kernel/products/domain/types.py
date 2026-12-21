"""Product identities shared by change selection, compatibility and releases."""

ARCHITECTURE_PRODUCT = "tastemaker"
PRODUCTS = ("ryo", ARCHITECTURE_PRODUCT, "asymptote")


def tag(product: str, version: str) -> str:
    """The release tag for this product version."""
    return f"idiomatic-sh-{product}-v{version}"
