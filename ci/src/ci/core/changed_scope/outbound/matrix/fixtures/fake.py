from ..errors import MatrixError
from ..interface import MatrixOutboundPort
from ..types import Rows


class FakeMatrix(MatrixOutboundPort):
    def jobs(self, operations: tuple[str, ...]) -> tuple[str, ...]:
        jobs = {"lint": ("lint",), "crate": ("crate",), "cross-os": ("check-cross-os", "check-cross-os-macos")}
        try:
            return tuple(job for operation in operations for job in jobs[operation])
        except KeyError as error:
            raise MatrixError("Unsupported operation") from error

    def suites(self, rows: Rows) -> Rows:
        if any(row["architecture"] != "arm64" for row in rows):
            raise MatrixError("Unsupported architecture")
        return tuple(dict(row, runner="local") for row in rows)
