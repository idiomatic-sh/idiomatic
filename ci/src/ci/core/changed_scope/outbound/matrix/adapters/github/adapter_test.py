from ...fixtures import contract
from . import factory


def test_contract():
    contract.check(
        factory.new(),
        ("check-lint", "crate"),
        "ubuntu-26.04-arm",
        {".github/actionlint.yaml", ".github/workflows/nightly.yml", ".github/workflows/release.yml"},
    )
