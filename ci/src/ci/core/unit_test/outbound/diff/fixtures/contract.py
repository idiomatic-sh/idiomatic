from ..interface import DiffOutboundPort


def check(port: DiffOutboundPort, root):
    changes = port.changes("main", None)
    assert changes.root == root
    assert changes.paths == ("README.md", "crates/a/src/lib.rs", "new file")
    explicit = port.changes(None, ("only",))
    assert explicit.paths == ("only",)
    assert explicit.root == root
    assert explicit.workspace_inputs == changes.workspace_inputs
