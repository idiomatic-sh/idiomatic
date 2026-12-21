from ci.core.secrets.application.scan import factory as scan_service
from ci.core.secrets.inbound.use_cases.scan import factory as scan_case
from ci.core.secrets.inbound.use_cases.scan.interface import (
    UseCasePort as ScanUseCasePort,
)
from ci.core.secrets.outbound.scan.adapters.betterleaks import factory as scan_provider


def build_scan() -> ScanUseCasePort:
    return scan_case.new(scan_service.new(scan_provider.new()))
