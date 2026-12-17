//! Unit tests for `NoFactReader` implementing `FactAccess`.
use super::interface::FactAccessServicePort;
use super::types::NoFactReader;
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use ryo_language::AbsenceCause;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort, NamedFillServicePort as _,
};
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::prepare::types::Demand;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Position;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::trees::interface::TreesServicePort;

#[test]
fn no_fact_source_returns_complete_refused_and_not_applicable_defaults() {
    check(&mut NoFactReader);
}

/// Check both plain and instrumented providers against the no-language contract.
fn check<F: FileFactsServicePort>(source: &mut F) {
    let comp = source.completeness();
    assert_eq!(comp.syntax, SyntaxCompleteness::Complete);
    assert_eq!(comp.lexical, SyntaxCompleteness::Complete);
    assert_eq!(source.fills_are_complete(), FillCompleteness::Complete);

    let mut store: Store = Store::default();
    let frozen = FrozenDictionary::default();
    let mut dict = ryo_symbols::factory::new(
        Off,
        ryo_symbols::lookup::factory::new(Off, ryo_symbols::history::factory::new(Off)),
    )
    .layer(&frozen);
    let prepared = Tables::prepare(&mut store, &Shape::from(Vec::new()));
    let mut filler = Tables::write_filled(&mut store, &prepared);
    let ans = F::Fill::from((&mut *source, &mut filler)).fill(
        Relation::SyntaxTree,
        &Demand::Exists,
        &mut dict,
    );
    assert_eq!(ans, FactAnswer::Refused(AbsenceCause::NoSuchConstruct));

    let tree = TreesServicePort::empty(&crate::scan::service_test::fake_store::trees(Off));
    let mut fillers = [&mut filler];
    let named = F::Named::from((&mut *source, &mut fillers[..])).named(NamedRequest {
        relations: &[],
        words: &mut dict,
    });
    assert_eq!(named.len(), 0_usize);

    let mut notes = Bytes::default();
    source.notes(tree.as_ref(), ByteSlice::from(&b""[..]), &mut notes);
    assert_eq!(Vec::<u8>::from(notes), Vec::<u8>::new());

    let context = RenderContext::from(String::new());
    let rendered = source
        .render(
            RenderRequest {
                node: Position::from(0_u32),
                context: &context,
            },
            &mut dict,
        )
        .expect("render ok");
    assert!(matches!(rendered, RenderOutcome::NotApplicable));
}

#[test]
fn bound_facts_preserves_provider_refusal() {
    fn run<A: FactAccessServicePort>(worker: &A) {
        let mut source = NoFactReader;
        let mut bound = A::File::from((worker, &mut source));
        check(&mut bound);
    }
    run(&super::factory::new(Off));
}
