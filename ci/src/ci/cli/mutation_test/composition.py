from ci.core.mutation_test.application.campaign import factory as campaign_service
from ci.core.mutation_test.application.mutations import factory as mutations_service
from ci.core.mutation_test.inbound.use_cases.campaign import factory as campaign_case
from ci.core.mutation_test.inbound.use_cases.campaign.interface import (
    UseCasePort as CampaignUseCasePort,
)
from ci.core.mutation_test.inbound.use_cases.mutations import factory as mutations_case
from ci.core.mutation_test.inbound.use_cases.mutations.interface import (
    UseCasePort as MutationsUseCasePort,
)
from ci.core.mutation_test.outbound.campaign.adapters.cargo import (
    factory as campaign_provider,
)
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_mutations() -> MutationsUseCasePort:
    return mutations_case.new(mutations_service.new(suites.new()))


def build_campaign() -> CampaignUseCasePort:
    return campaign_case.new(campaign_service.new(campaign_provider.new()))
