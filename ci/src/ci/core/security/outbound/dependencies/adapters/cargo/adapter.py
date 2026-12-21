from __future__ import annotations

import subprocess

from ci.core.security.domain.requests.types import Dependencies

from ...errors import DependenciesError
from ...interface import DependenciesOutboundPort


class CargoAdapter(DependenciesOutboundPort):
    def run(self, request: Dependencies) -> int:
        try:
            return subprocess.run(["cargo-deny", "check", "bans", "licenses", "sources"], check=False).returncode
        except OSError as error:
            raise DependenciesError("Could not run dependencies") from error
