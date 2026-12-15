//! Unit tests for `NoFactSource` implementing `FactAccess`.

use super::interface::FactAccess as _;
use super::types::NoFactSource;
use crate::scan::service_test::fake_store::Store;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, FactAnswer, FillCompleteness, NamedRequest, SyntaxCompleteness,
};
use ryo_operators::{Demand, RenderContext, RenderOutcome, RenderRequest};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

use ryo_table::{table::{types::Position, schema::Shape}, worker_tables::interface::WorkerTablesServicePort as Tables};

#[test]
fn no_fact_source_returns_complete_refused_and_not_applicable_defaults() {
    let mut source = NoFactSource;
    let comp = super::interface::FactAccess::<instrumentation::Off>::completeness(&source);
    assert_eq!(comp.syntax, SyntaxCompleteness::Complete);
    assert_eq!(comp.lexical, SyntaxCompleteness::Complete);
    assert_eq!(
        super::interface::FactAccess::<instrumentation::Off>::fills_are_complete(&source),
        FillCompleteness::Complete
    );

    let mut store: Store = Store::default();
    let frozen = FrozenDictionary::default();
    let mut dict = ryo_symbols::factory::new(instrumentation::Off).layer(&frozen);
    let prepared = Tables::prepare(&mut store, &Shape::from(Vec::new()));
    let mut filler = Tables::write_filled(&mut store, &prepared);
    let ans = super::interface::FactAccess::<instrumentation::Off>::fill(
        &mut source,
        Relation::SyntaxTree,
        &Demand::Exists,
        &mut dict,
        &mut filler,
    );
    assert_eq!(ans, FactAnswer::Refused(AbsenceCause::NoSuchConstruct));

    let tree = ryo_tree::trees::interface::TreesServicePort::empty(&crate::scan::service_test::fake_store::trees(instrumentation::Off));
    let mut fillers = [filler];
    let named = super::interface::FactAccess::<instrumentation::Off>::named(
        &mut source,
        NamedRequest {
            relations: &[],
            words: &mut dict,
        },
        &mut fillers,
    );
    assert_eq!(named.len(), 0_usize);

    let mut notes = Bytes::default();
    source.notes(&tree, ByteSlice::from(&b""[..]), &mut notes);
    assert_eq!(Vec::<u8>::from(notes), Vec::<u8>::new());

    let context = RenderContext::from(String::new());
    let rendered = super::interface::FactAccess::<instrumentation::Off>::render(
        &mut source,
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
    let mut source = NoFactSource;
    let mut bound = super::service::BoundFacts::new(&mut source, &instrumentation::Off);
    let mut store = Store::default();
    let prepared = Tables::prepare(&mut store, &Shape::from(Vec::new()));
    let mut filler = Tables::write_filled(&mut store, &prepared);
    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let answer = bound.fill(
        Relation::SyntaxTree,
        &Demand::Exists,
        &mut dict,
        &mut filler,
    );
    assert_eq!(answer, FactAnswer::Refused(AbsenceCause::NoSuchConstruct));
}
