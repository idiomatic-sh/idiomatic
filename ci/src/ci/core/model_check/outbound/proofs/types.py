from ci.core.model_check.domain.requests.types import Evidence

__all__ = ["Discovery", "Evidence"]

Discovery = tuple[int, tuple[str, ...]]
