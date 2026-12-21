from ci.core.changed_scope.domain.suites.errors import Refused
from ci.core.changed_scope.domain.suites.types import Request
from ci.kernel.products.domain.types import PRODUCTS

SUITE_ROWS = (
    ("x86_64", "32bit", "full"),
    ("arm64", "cpu-instructions", "cpu-instructions"),
    ("x86_64", "benchmarks", "full"),
    ("x86_64", "mutations", "full"),
    ("x86_64", "model-check", "model-check"),
    ("x86_64", "fuzz", "fuzz"),
)

FEATURES = {
    "32bit": "acceptance_test",
    "cpu-instructions": "performance",
    "benchmarks": "performance",
    "mutations": "mutation_test",
    "model-check": "model_check",
    "fuzz": "fuzz",
}

OPT_IN = {"model-check", "fuzz"}


def select(request: Request, declared: dict[str, frozenset[str] | None]) -> tuple[str, ...]:
    if request.product not in declared:
        raise Refused(f"{request.product} is not a product: {', '.join(PRODUCTS)}")
    own = declared[request.product]
    if own is None:
        raise Refused(f"{request.product} has no suite manifest")
    anyone = set().union(*(each for each in declared.values() if each is not None))
    unknown = [group for group in request.asked if group not in anyone]
    if unknown:
        raise Refused(f"no product declares {', '.join(unknown)}")
    kept = tuple(group for group in request.asked if group in own)
    if not kept:
        raise Refused(f"{request.product} declares none of {', '.join(request.asked)}")
    return kept
