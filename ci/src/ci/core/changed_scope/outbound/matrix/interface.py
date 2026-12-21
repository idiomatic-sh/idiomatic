from typing import Protocol

from .types import Rows


class MatrixOutboundPort(Protocol):
    def jobs(self, operations: tuple[str, ...]) -> tuple[str, ...]: ...
    def suites(self, rows: Rows) -> Rows: ...
