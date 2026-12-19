//! Bind the `rayon` adapter to the Rust provider.
use super::adapter::JobSchedulingRayonAdapter;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use ryo_language::Instruments;

/// The rayon job scheduling adapter: it runs the jobs on the rayon pool its caller runs on.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments) -> impl JobSchedulingOutboundPort {
    JobSchedulingRayonAdapter::new(kit)
}
