from .contract import GROUP, SHARD, assert_contract
from .fake import FakeSuites


def test_contract():
    assert_contract(FakeSuites({GROUP: 0, SHARD: 17}))
