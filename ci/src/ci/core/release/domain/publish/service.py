from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import Product
from ci.kernel.products.domain.types import tag


def verified_product(products: list[Product], ref: str) -> Product:
    if len(products) != 1:
        raise Refused("publish one verified product per tag")
    product = products[0]
    expected = tag(product.name, product.version)
    suffix = "-sdk" if product.command is None else ""
    if ref != f"refs/tags/{expected}" or product.package != f"idiomatic-sh-{product.name}{suffix}":
        raise Refused(f"publishing requires the manifest tag {expected}")
    return product


def version_matches(product: Product, printed: str) -> bool:
    """A version with its optional linked-provider catalog."""
    expected = f"{product.command} {product.version}"
    if product.reports_providers:
        return printed.endswith(")\n") and printed.partition(" (")[0] == expected
    return printed == f"{expected}\n"
