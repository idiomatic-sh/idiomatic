from ci.core.changed_scope.domain.changes import service


def test_release_is_root_only_but_shared_product_policy_and_workspace_inputs_fan_out():
    assert not service.shared("ci/src/ci/cli/release/command.py")
    assert service.shared("ci/src/ci/kernel/products/domain/types.py")
    assert service.shared("ci/pyproject.toml")
    assert service.shared("ci/uv.lock")


def test_dependency_closure_terminates_on_cycles():
    assert service._reverse_closure({"a"}, {"a": frozenset({"b"}), "b": frozenset({"a"})}) == {"a", "b"}
