from ..domain.types import Scope
from ..interface import PackagesOutboundPort
from ..types import PackagesResult


class FakePackages(PackagesOutboundPort):
    def select(self, scope: Scope) -> PackagesResult:
        if not scope.names.strip():
            return PackagesResult(all_packages=True)
        return PackagesResult(packages=("demo",) if scope.target != "bench" else ())
