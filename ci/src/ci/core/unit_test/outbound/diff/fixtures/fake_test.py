from ..types import Changes
from . import contract
from .fake import FakeDiff


def test_contract(tmp_path):
    contract.check(FakeDiff(Changes(tmp_path, ("README.md", "crates/a/src/lib.rs", "new file"))), tmp_path)
