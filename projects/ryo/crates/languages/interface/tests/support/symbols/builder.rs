//! Compose the production symbol service in provider fixtures.
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use instrumentation::Instruments;

/// Bind dictionary operations to the recorder chosen by the fixture.
pub fn new<I>(instruments: I) -> impl Dictionaries<Instruments = I>
where
    I: Instruments,
{
    ryo_symbols::factory::new(instruments)
}
