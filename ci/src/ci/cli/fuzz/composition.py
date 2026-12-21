from ci.core.fuzz.application.campaign import factory as campaign_service
from ci.core.fuzz.application.corpus import factory as corpus_service
from ci.core.fuzz.inbound.use_cases.campaign import factory as campaign_case
from ci.core.fuzz.inbound.use_cases.campaign.interface import (
    UseCasePort as CampaignUseCasePort,
)
from ci.core.fuzz.inbound.use_cases.corpus import factory as corpus_case
from ci.core.fuzz.inbound.use_cases.corpus.interface import (
    UseCasePort as CorpusUseCasePort,
)
from ci.core.fuzz.outbound.corpus.adapters.cargo import factory as corpus_provider
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_corpus() -> CorpusUseCasePort:
    return corpus_case.new(corpus_service.new(corpus_provider.new()))


def build_campaign() -> CampaignUseCasePort:
    return campaign_case.new(campaign_service.new(suites.new()))
