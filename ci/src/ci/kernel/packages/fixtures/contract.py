from ..domain.types import Scope
from ..interface import PackagesOutboundPort
from ..types import PackagesResult


def assert_contract(port: PackagesOutboundPort) -> None:
    assert port.select(Scope(" ")) == PackagesResult(all_packages=True)
    assert port.select(Scope("demo")) == PackagesResult(packages=("demo",))
    assert port.select(Scope("demo, demo", "bdd")) == PackagesResult(packages=("demo",))
    assert port.select(Scope("demo", "bench")) == PackagesResult()


def assert_mandatory_selection(execute) -> None:
    """A selector with no matches must never turn a required check green."""
    import pytest

    from .fake import FakePackages

    class NoMatches(FakePackages):
        def select(self, scope: Scope) -> PackagesResult:
            if scope.names == "empty":
                assert scope.target is None
                return PackagesResult()
            return super().select(scope)

    class UnexpectedRunner:
        def run(self, *args):
            pytest.fail("empty selection must not launch an unscoped check")

    selector = NoMatches()
    assert_contract(selector)
    with pytest.raises(ValueError, match="mandatory"):
        execute(UnexpectedRunner(), selector)
