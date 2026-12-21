from __future__ import annotations

import dataclasses


@dataclasses.dataclass(frozen=True)
class Request:
    """One product at a single revision."""

    revision: str
    product: str
    push: bool
