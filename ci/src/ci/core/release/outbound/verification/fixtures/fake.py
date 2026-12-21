from __future__ import annotations

from ci.core.release.outbound.verification.interface import VerificationOutboundPort


class FakeVerification(VerificationOutboundPort):
    def __init__(self, verified=frozenset({"ryo", "asymptote"})):
        self.verified = verified
        self.calls = []

    def products(self, revision: str, *, require_tip: bool = False) -> frozenset[str]:
        self.calls.append((revision, require_tip))
        return self.verified
