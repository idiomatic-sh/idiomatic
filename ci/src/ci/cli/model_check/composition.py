from ci.core.model_check.application.proofs import factory as proofs_service
from ci.core.model_check.application.verification import factory as verification_service
from ci.core.model_check.inbound.use_cases.proofs import factory as proofs_case
from ci.core.model_check.inbound.use_cases.proofs.interface import (
    UseCasePort as ProofsUseCasePort,
)
from ci.core.model_check.inbound.use_cases.verification import (
    factory as verification_case,
)
from ci.core.model_check.inbound.use_cases.verification.interface import (
    UseCasePort as VerificationUseCasePort,
)
from ci.core.model_check.outbound.proofs.adapters.kani import factory as proofs_provider
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_proofs() -> ProofsUseCasePort:
    return proofs_case.new(proofs_service.new(proofs_provider.new()))


def build_verification() -> VerificationUseCasePort:
    return verification_case.new(verification_service.new(suites.new()))
