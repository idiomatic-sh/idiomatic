import subprocess

from ci.core.mutation_test.domain.requests.types import Campaign

from ...errors import CampaignError
from ...interface import CampaignOutboundPort


class CargoAdapter(CampaignOutboundPort):
    def run(self, request: Campaign) -> int:
        try:
            command = ["cargo", "mutants"]
            if request.in_place:
                command.append("--in-place")
            for package in request.packages:
                command.extend(("--package", package))
            if request.shard:
                command.extend(("--shard", request.shard, "--sharding", "round-robin"))
            command.extend(
                (
                    "--test-tool=nextest",
                    "--timeout=60",
                    "--build-timeout=300",
                    "--cap-lints=true",
                    "--cargo-arg=--locked",
                    "--output",
                    request.output,
                )
            )
            return subprocess.run(command, check=False).returncode
        except OSError as error:
            raise CampaignError("Could not run campaign") from error
