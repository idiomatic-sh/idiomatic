//! Bind all dictionary components to the caller's instruments.
use crate::intern::interface::InternServicePort;
use crate::{history, intern, lookup};
use instrumentation::Instruments;

/// Open independently mutable dictionaries measured with the selected instruments.
#[must_use = "open a layer or a seeded worker with the returned dictionary service"]
pub fn new<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = history::factory::new(kit.clone());
    let lookup = lookup::factory::new(kit.clone(), history.clone());
    intern::factory::new(kit, history, lookup)
}
