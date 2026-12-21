import dataclasses


@dataclasses.dataclass(frozen=True)
class WorkspaceCrates:
    """One product's workspace crates and local reverse-dependency graph, with repo-relative POSIX paths."""

    members: dict[str, str] = dataclasses.field(default_factory=dict)
    rdeps: dict[str, frozenset[str]] = dataclasses.field(default_factory=dict)
    external_rdeps: dict[str, frozenset[str]] = dataclasses.field(default_factory=dict)
