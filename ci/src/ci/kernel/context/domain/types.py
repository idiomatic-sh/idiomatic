from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Revision:
    base: str
    reference: str
