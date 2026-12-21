from ..errors import MatrixError
from ..interface import MatrixOutboundPort
from ..types import Rows


class FakeMatrix(MatrixOutboundPort):
    def repository_inputs(self) -> frozenset[str]:
        return frozenset({"settings"})

    def jobs(self, operations: tuple[str, ...]) -> tuple[str, ...]:
        if any(name not in {"lint", "crate"} for name in operations):
            raise MatrixError("Unsupported operation")
        return operations

    def suites(self, rows: Rows) -> Rows:
        if any(row["architecture"] != "arm64" for row in rows):
            raise MatrixError("Unsupported architecture")
        return tuple(dict(row, runner="local") for row in rows)
