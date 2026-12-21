from typing import Protocol

from ci.core.fuzz.domain.requests.types import Corpus


class UseCasePort(Protocol):
    def run(self, request: Corpus) -> int: ...
