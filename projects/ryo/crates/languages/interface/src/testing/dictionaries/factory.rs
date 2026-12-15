//! Compose the production symbol service in provider fixtures.

/// Bind dictionary operations to the recorder chosen by the fixture.
pub fn new<I>(instruments: I) -> impl crate::Dictionaries<Instruments = I>
where
    I: crate::Instruments,
{
    ryo_symbols::factory::new(instruments)
}
