//! Bind the compilation recorder.
use super::concepts::flow_compile::interface::FlowCompileServicePort;
use super::interface::PackCompileServicePort;
use super::service::PackCompileService;
use instrumentation::Instruments;

/// Construct a structural pack compiler.
pub fn new(
    flows: impl FlowCompileServicePort,
    instruments: impl Instruments,
) -> impl PackCompileServicePort {
    PackCompileService::new(flows, instruments)
}
