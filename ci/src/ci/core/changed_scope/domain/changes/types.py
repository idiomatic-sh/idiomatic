from __future__ import annotations

import dataclasses


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to decide: the event that started the run, a hand run's product, and the PR's base branch."""

    event: str
    product: str
    base: str = ""
    repository_inputs: frozenset[str] = frozenset()


@dataclasses.dataclass(frozen=True)
class CrateTarget:
    """One affected crate within a product, matching `--groups crate/<crate>` in the product manifest."""

    product: str
    crate: str


@dataclasses.dataclass(frozen=True)
class Plan:
    """The affected inputs and the only jobs allowed to skip."""

    products: tuple[str, ...]
    crates: tuple[CrateTarget, ...]
    perf_products: tuple[str, ...]
    skips: tuple[str, ...]
    lint_only: tuple[str, ...] = ()
    # Ratchet locks select only their owners for crate shards, but require workspace checks.
    lock_products: frozenset[str] = frozenset()

    @property
    def lint_products(self) -> tuple[str, ...]:
        """Include lint-only consumers without adding them to the verified products."""
        return self.products + self.lint_only

    def shards(self) -> list[dict[str, str]]:
        """One independent Linux job per affected crate."""
        return [{"product": item.product, "groups": f"crate/{item.crate}"} for item in self.crates]
