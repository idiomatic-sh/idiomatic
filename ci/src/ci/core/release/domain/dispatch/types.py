from __future__ import annotations

import dataclasses


@dataclasses.dataclass(frozen=True)
class Request:
    """The product and the commit at which it was tagged."""

    product: str
    commit: str
