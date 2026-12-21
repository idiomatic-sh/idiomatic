import subprocess

from ...fixtures.contract import assert_contract
from . import factory


def test_contract(monkeypatch):
    monkeypatch.setattr(
        subprocess,
        "check_output",
        lambda cmd: (
            b'{"workspace_members":["app"],"packages":[{"id":"app","name":"demo","targets":[{"kind":["test"],"name":"bdd"}]}]}'
        ),
    )
    assert_contract(factory.new())


def test_package_arguments():
    import pytest

    from ...types import PackagesResult
    from .adapter import package_args

    assert package_args(PackagesResult(all_packages=True)) == ["--workspace"]
    assert package_args(PackagesResult(packages=("one", "two"))) == ["-p", "one", "-p", "two"]
    with pytest.raises(ValueError, match="without selected"):
        package_args(PackagesResult())
    with pytest.raises(ValueError, match="either"):
        PackagesResult(True, ("one",))
