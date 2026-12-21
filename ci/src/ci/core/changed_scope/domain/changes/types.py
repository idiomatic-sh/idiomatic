from __future__ import annotations

import dataclasses


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to decide: the event that started the run, a hand run's product, and the PR's base branch."""

    event: str
    product: str
    base: str = ""


@dataclasses.dataclass(frozen=True)
class CrateTarget:
    """One affected crate within a product, matching `--groups crate/<crate>` in the product manifest."""

    product: str
    crate: str

    def shard(self) -> dict[str, str]:
        return {"product": self.product, "groups": f"crate/{self.crate}"}


@dataclasses.dataclass(frozen=True)
class Plan:
    """The affected inputs and the only jobs allowed to skip."""

    products: tuple[str, ...]
    affected_crates: tuple[CrateTarget, ...]
    perf_products: tuple[str, ...]
    skips: tuple[str, ...]
    lint_only: tuple[str, ...] = ()
    # Ratchet locks select only their owners for crate shards, but require workspace checks.
    lock_products: frozenset[str] = frozenset()
    architecture_only: tuple[str, ...] = ()
    canaries: tuple[CrateTarget, ...] = ()
    replay_crates: tuple[CrateTarget, ...] = ()
    harness_checks: frozenset[str] = frozenset()

    @property
    def cross_os_crates(self) -> tuple[CrateTarget, ...]:
        return tuple(dict.fromkeys((*self.affected_crates, *self.canaries)))

    @property
    def crates(self) -> tuple[CrateTarget, ...]:
        """Linux also runs the consumers of shared scaffold definitions."""
        return tuple(dict.fromkeys((*self.cross_os_crates, *self.replay_crates)))

    @property
    def coverage_crates(self) -> tuple[CrateTarget, ...]:
        return self.cross_os_crates if "coverage" in self.harness_checks else self.affected_crates

    @property
    def msrv_products(self) -> tuple[str, ...]:
        if "msrv" in self.harness_checks:
            return tuple(crate.product for crate in self.canaries)
        return self.products

    @property
    def architecture_products(self) -> tuple[str, ...]:
        return self.products + self.architecture_only

    @property
    def lint_products(self) -> tuple[str, ...]:
        """Include lint-only consumers without adding them to the verified products."""
        return self.architecture_products + self.lint_only

    def shards(self) -> list[dict[str, str]]:
        """One independent Linux job per affected crate."""
        return [item.shard() for item in self.crates]
