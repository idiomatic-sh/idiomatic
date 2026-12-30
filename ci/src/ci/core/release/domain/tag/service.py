from ci.core.release.domain.tag.errors import Refused
from ci.core.release.domain.tag.types import Request
from ci.kernel.products.domain.types import RELEASE_PRODUCTS, tag


def validate(product: str) -> None:
    if product not in RELEASE_PRODUCTS:
        raise Refused(f"unknown product {product!r}")


def propose(request: Request, version: str | None) -> str:
    if not version:
        raise Refused(f"no workspace version for {request.product} at {request.revision}")
    return tag(request.product, version)
