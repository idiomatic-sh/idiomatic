from ci.core.release.domain.dispatch.errors import Refused
from ci.core.release.domain.dispatch.types import Request
from ci.kernel.products.domain.types import RELEASE_PRODUCTS


def validate(request: Request) -> None:
    if not request.commit.strip():
        raise Refused("commit SHA is required")
    if request.product not in RELEASE_PRODUCTS:
        raise Refused(f"unknown product {request.product!r}")
