from dataclasses import dataclass

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Scan:
    """Inputs for scan."""

    history: bool

    def __post_init__(self):
        if not service.valid_history(self.history):
            raise InvalidRequest("history must be a boolean")
