from ..errors import MatrixError
from ..interface import MatrixOutboundPort
from ..types import Rows


class FakeMatrix(MatrixOutboundPort):
    def jobs(self, operations: tuple[str, ...]) -> tuple[str, ...]:
        jobs = {"lint": "lint", "crate": "crate", "cross-os": "check-cross-os"}
        try:
            return tuple(jobs[operation] for operation in operations)
        except KeyError as error:
            raise MatrixError("Unsupported operation") from error

    def suites(self, rows: Rows) -> Rows:
        if any(row["architecture"] != "arm64" for row in rows):
            raise MatrixError("Unsupported architecture")
        return tuple(dict(row, runner="local") for row in rows)
