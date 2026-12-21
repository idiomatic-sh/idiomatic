from ...errors import MatrixError
from ...interface import MatrixOutboundPort
from ...types import Rows

JOBS = {
    "lint": "check-lint",
    "architecture": "check-architecture",
    "cross-os": "check-cross-os",
    "coverage": "check-coverage",
    "gates": "check-gates",
    "tests": "check-tests",
    "msrv": "check-msrv",
    "crate": "crate",
    "performance": "check-perf",
}
RUNNERS = {"x86_64": "ubuntu-26.04", "arm64": "ubuntu-26.04-arm"}


class GithubAdapter(MatrixOutboundPort):
    def repository_inputs(self) -> frozenset[str]:
        return frozenset({".github/workflows/nightly.yml", ".github/workflows/release.yml", ".github/actionlint.yaml"})

    def jobs(self, operations: tuple[str, ...]) -> tuple[str, ...]:
        try:
            return tuple(JOBS[name] for name in operations)
        except KeyError as error:
            raise MatrixError(f"Unknown verification operation {error}") from error

    def suites(self, rows: Rows) -> Rows:
        result = []
        for entry in rows:
            row = entry.copy()
            try:
                row["runner"] = RUNNERS[row.pop("architecture")]
            except KeyError as error:
                raise MatrixError(f"Unknown suite architecture {error}") from error
            row["selector"] = f"--tool={row['tool']}" if "tool" in row else f"--groups={row['group']}"
            result.append(row)
        return tuple(result)
