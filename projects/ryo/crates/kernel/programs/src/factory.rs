//! Compose a loader with its instrumented parsing, admission and assembly services.
use crate::load::concepts::{admission, assembly, catalog_parse};
use crate::load::{self, interface::LoadServicePort};
use instrumentation::Instruments;
use ryo_operators::Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::{catalog::interface::Catalog, terms::interface::Terms};
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind a group loader to the caller's compiler, relation vocabulary and symbol store.
#[must_use = "Use the loader to prepare a group of rules."]
pub fn new<I>(
    parse: impl ParseServicePort,
    lower: impl LowerServicePort,
    prepare: impl Prepare + Send,
    terms: impl Terms + Send + Sync,
    catalog: impl Catalog + Send + Sync,
    dictionaries: impl InternServicePort<Instruments = I>,
    instruments: I,
) -> impl LoadServicePort
where
    I: Instruments,
{
    let parser = catalog_parse::factory::new(parse, instruments.clone());
    let admission = admission::factory::new(catalog, instruments.clone());
    let assembly = assembly::factory::new(
        lower,
        prepare,
        terms,
        dictionaries,
        admission,
        instruments.clone(),
    );
    load::factory::new(parser, assembly, instruments)
}
