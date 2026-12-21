from ci.core.fuzz.outbound.corpus.interface import CorpusOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: CorpusOutboundPort) -> ServicePort:
    return Service(provider)
