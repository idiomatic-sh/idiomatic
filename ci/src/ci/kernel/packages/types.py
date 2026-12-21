from __future__ import annotations

from dataclasses import dataclass

from .domain.types import Scope

__all__ = ["PackagesResult", "Scope"]


@dataclass(frozen=True, slots=True)
class PackagesResult:
    all_packages: bool = False
    packages: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        if self.all_packages and self.packages:
            raise ValueError("Select either all packages or named packages")

    def __bool__(self) -> bool:
        return self.all_packages or bool(self.packages)
