//! Compose the production symbol service in provider fixtures.
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;

/// Bind dictionary operations to the recorder chosen by the fixture.
pub(crate) fn new<I>(instruments: I) -> impl Dictionaries<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(instruments.clone());
    let lookup = ryo_symbols::lookup::factory::new(instruments.clone(), history);
    ryo_symbols::factory::new(instruments, lookup)
}
