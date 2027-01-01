from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import Product
from ci.kernel.products.domain.types import expected_package, tag


def verified_product(products: list[Product], ref: str) -> Product:
    if len(products) != 1:
        raise Refused("publish one verified product per tag")
    product = products[0]
    expected = tag(product.name, product.version)
    if ref != f"refs/tags/{expected}" or product.package != expected_package(product.name, product.command):
        raise Refused(f"publishing requires the manifest tag {expected}")
    return product


def publishable_to_registry(publish: object, registry: str) -> bool:
    """Whether a manifest's publish setting permits publishing to `registry`."""
    return publish is None or publish is True or (isinstance(publish, list) and registry in publish)


def version_matches(product: Product, printed: str) -> bool:
    """A version with its optional linked-provider catalog."""
    expected = f"{product.command} {product.version}"
    if product.reports_providers:
        return printed.endswith(")\n") and printed.partition(" (")[0] == expected
    return printed == f"{expected}\n"
