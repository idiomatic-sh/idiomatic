from typing import Protocol

from ci.core.fuzz.domain.requests.types import Corpus


class ServicePort(Protocol):
    def execute(self, request: Corpus) -> int: ...
