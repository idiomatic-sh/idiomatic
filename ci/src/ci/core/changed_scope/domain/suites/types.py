from __future__ import annotations

import dataclasses


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to do: the product, and the groups the job asks of every product, in order."""

    product: str
    asked: tuple[str, ...]
