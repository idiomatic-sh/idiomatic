//! Constructor-injection factory for `load` port adapters.

use super::adapters::programs::adapter::LoadProgramsAdapter;
use super::interface::LoadPort;
use instrumentation::Instruments;
use ryo_programs::Load;

/// Wraps a `ryo_programs::Load` service as the `load` port.
#[must_use = "use the constructed programs load adapter as a LoadPort"]
pub fn programs<L, I>(loader: L, kit: I) -> impl LoadPort
where
    L: Load + 'static,
    I: Instruments,
{
    LoadProgramsAdapter::new(loader, kit)
}
