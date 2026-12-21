from ci.core.release.outbound.workflows.interface import WorkflowsOutboundPort


def check(
    port: WorkflowsOutboundPort,
):
    run_id = port.dispatch("idiomatic-sh-ryo-v0.2.0", {"product": "ryo"})
    assert run_id == "200"
    assert port.watch(run_id) is None
