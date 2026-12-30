import pytest

from . import service
from .errors import InvalidSuite
from .types import Tests


@pytest.mark.parametrize(
    "group",
    [
        "crate/cli,coverage,test-benches,test-bdd",
        "crate/,test-benches,test-bdd",
        "crate/../cli,test-benches,test-bdd",
        "crate/cli,test-benches",
        "crate/cli,test-bdd,test-benches",
        "coverage",
    ],
)
def test_rejects_other_suites(group):
    with pytest.raises(InvalidSuite):
        service.validate_suite(group, False)
    with pytest.raises(InvalidSuite):
        Tests(".", group, False, False, False, None)


def test_accepts_exact_groups_only():
    assert service.validate_suite("crate/column-pool,test-benches,test-bdd", False) is None
    assert service.validate_suite("crate/cli,crate/core,test-benches,test-bdd", False) is None
    with pytest.raises(InvalidSuite):
        service.validate_suite("memory", True)
