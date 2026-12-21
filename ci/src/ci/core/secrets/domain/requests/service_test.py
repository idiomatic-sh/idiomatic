from . import service


def test_history_flag_is_explicit():
    assert service.valid_history(True)
    assert service.valid_history(False)
    assert not service.valid_history("false")
