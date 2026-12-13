//! Builds the job scheduling adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The rayon job scheduling adapter: it runs the jobs on the rayon pool its caller runs on.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn rayon<I>(
    instruments: I,
) -> impl crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::rayon::adapter::JobSchedulingRayonAdapter { instruments }
}
