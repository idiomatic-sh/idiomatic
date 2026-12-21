import pytest

from ci.core.changed_scope.domain.suites import service
from ci.core.changed_scope.domain.suites.errors import Refused
from ci.core.changed_scope.domain.suites.types import Request


def test_only_declared_groups_survive_in_request_order():
    assert service.select(
        Request("alpha", ("one", "two", "three")), {"alpha": frozenset({"one", "three"}), "beta": frozenset({"two"})}
    ) == ("one", "three")


def test_an_empty_selection_is_refused():
    with pytest.raises(Refused, match="declares none"):
        service.select(Request("alpha", ("two",)), {"alpha": frozenset(), "beta": frozenset({"two"})})
