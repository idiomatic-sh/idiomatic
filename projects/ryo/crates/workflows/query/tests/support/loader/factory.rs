//! Real RyoQL syntax, program loader, and program snapshot factories for loader tests and replays.
use super::{catalog, plan};
use instrumentation::Instruments;
use ryo_operators::prepare::concepts::logical_program;
use ryo_programs::load::concepts::{admission, assembly, catalog_parse};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::program_text::interface::ProgramTextServicePort;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;

/// Assembles the RyoQL program text grammar service bound to `kit`.
fn grammar<I>(kit: I) -> impl ProgramTextServicePort
where
    I: Instruments,
{
    ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit,
    )
}

/// Assembles the RyoQL syntax reader service bound to `kit`.
pub(crate) fn ryoql_syntax<I>(kit: I) -> impl RyoQlSyntaxServicePort
where
    I: Instruments,
{
    ryo_ryoql::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit)
}

/// Assembles the RyoQL parser service bound to `kit`.
fn parse<I>(kit: I) -> impl ParseServicePort
where
    I: Instruments,
{
    ryo_ryoql::factory::new(ryoql_syntax(kit.clone()), kit)
}

/// Assembles the full program loader service bound to `kit`.
pub(crate) fn load<I>(kit: I) -> impl LoadServicePort
where
    I: Instruments,
{
    let words = catalog::dictionaries(kit.clone());
    let parser = catalog_parse::factory::new(parse(kit.clone()), kit.clone());
    let adm = admission::factory::new(catalog::catalog(kit.clone()), kit.clone());
    let asm = assembly::factory::new(
        plan::lower(kit.clone()),
        logical_program::factory::new(kit.clone()),
        plan::prepare(words.clone(), kit.clone()),
        catalog::terms(kit.clone()),
        words,
        adm,
        kit.clone(),
    );
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::load::factory::new(parser, asm, kit)
    })
    .loader()
}
