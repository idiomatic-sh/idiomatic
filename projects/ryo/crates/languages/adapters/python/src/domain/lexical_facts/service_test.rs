//! Unit tests for the `lexical_facts` service.
use super::interface::LexicalProjectionServicePort as _;
use super::interface::{LexicalFactsServicePort, LexicalVocabulary};
use super::types::{
    ProvenanceWords, QualifiedNameRowMatch, ReferenceRowMatch, ResolutionSource, ResolvesRowMatch,
    ScopeRowMatch,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::interface::ModelViewServicePort as _;
use crate::domain::model_view::types::{FillBuffers, PythonFile};
use std::sync::Arc;

use crate::domain::model_view::types::{ModelPart, QualifiedPath};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Positions, REBIND};
use crate::fixtures::{contracts, relations};
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Missing;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::QualifiedName;
use ryo_language::QualifiedNameRow;
use ryo_language::ReferenceRow;
use ryo_language::ReportText;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::ScopeRow;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as Terms;
use ryo_language::UnknownReason;
use ryo_replay::PointProbe;

/// Minimal row collector for `ScopeRow`.
#[derive(Default)]
struct ScopeSink(Vec<ScopeRow>);

impl Rows<ScopeRow> for ScopeSink {
    fn write(&mut self, row: ScopeRow) {
        self.0.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _cause: ReportText<'_>, _missing: Missing) {}
}

type Input = &'static str;
type Value = usize;
type Failure = ();

/// Case rows checking lexical scope row emission.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_alone_has_one_scope"),
        word: Word::Succeeds,
        input: || "x = 1\n",
        expect: Expect::Value(1_usize),
    },
    Case {
        name: CaseName("module_and_function_have_two_scopes"),
        word: Word::Succeeds,
        input: || "def f():\n    return 1\n",
        expect: Expect::Value(2_usize),
    },
];

/// Emits scope rows via `LexicalFactsService::scope_rows` and returns their count.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let mut count = 0_usize;
    model_view::viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let mut sink = ScopeSink::default();
        let service = contracts::lexical_facts(
            contracts::spelling(),
            contracts::nodes(),
            &contracts::model_lookups(contracts::scopes(), QuietKit),
        );
        projection(
            &*service,
            &mut view.projection(source, &mut FillBuffers::default()),
            &mut sink,
        )
        .scope_rows();
        count = sink.0.len();
    });
    count
}

/// The qualified-name writer and its label batch run on the selected worker.
fn qualified_names_use_the_worker_recorder() {
    for name in [
        "ryo_python::domain::lexical_facts::service::LexicalWriter.qualified_name_rows",
        "ryo_python::domain::model_names::service::NameBatch.fixed_words",
    ] {
        let point = PointProbe::new(name);
        let reader = contracts::probe(point.worker(), point.storage());
        let source = Source::Fixture(
            &[(
                "input.py",
                include_str!("../../../tests/fixtures/relations/qualified_name/input.py"),
            )],
            relations::named("qualified_name"),
        );
        let count = contract::check(source, |path, text| {
            point
                .verify_once(|| reader.reading::<QualifiedName>(path, text))
                .expect("one worker call per qualified-name projection")
        });
        assert_eq!(count, 2);
    }
}

/// A local reference carries no canonical import path.
fn local_name(occurrence: NodeId, span: ByteSpan) -> (ProvenanceWords, QualifiedNameRowMatch) {
    let labels = ProvenanceWords {
        import: 1.into(),
        builtin: 2.into(),
        local: 3.into(),
        unresolved: 4.into(),
        ambiguous: 5.into(),
    };
    let expected_name = QualifiedNameRowMatch::Row(QualifiedNameRow {
        id: occurrence,
        path: Terms::unknown_symbol(
            &ryo_provider_fixtures::terms(QuietKit),
            UnknownReason::from(23),
        ),
        provenance: 3.into(),
        since_major: 0.into(),
        since_minor: 0.into(),
        file: FileId::from(0),
        span,
    });
    (labels, expected_name)
}

/// Check the second definition, its predecessor and the read following both assignments.
fn check(service: &impl LexicalFactsServicePort) {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut graph = indexed.view(&mut fixture, FileId::from(0));
    let mut storage = FillBuffers::default();
    let mut file = graph.projection(REBIND, &mut storage);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );

    let expected_scope = Positions(vec![contracts::node(0)]);
    let mut scope = Positions::default();
    assert_ne!(scope, expected_scope);
    projection(service, &mut file, &mut scope).scope_rows();
    assert_eq!(scope, expected_scope);

    let expected_reference = Positions(vec![contracts::node(8)]);
    let mut reference = Positions::default();
    assert_ne!(reference, expected_reference);
    projection(service, &mut file, &mut reference).reference_rows(&mut words);
    assert_eq!(reference, expected_reference);

    let expected_resolves = Positions(vec![contracts::node(5)]);
    let mut resolves = Positions::default();
    assert_ne!(resolves, expected_resolves);
    projection(service, &mut file, &mut resolves).resolves_rows(&mut words);
    assert_eq!(resolves, expected_resolves);

    let expected_defines = Positions(vec![contracts::node(2), contracts::node(5)]);
    let mut defines = Positions::default();
    assert_ne!(defines, expected_defines);
    projection(service, &mut file, &mut defines).defines_rows(&mut words);
    assert_eq!(defines, expected_defines);

    let expected_qualified_name = Positions(vec![contracts::node(8)]);
    let mut qualified_name = Positions::default();
    assert_ne!(qualified_name, expected_qualified_name);
    projection(service, &mut file, &mut qualified_name).qualified_name_rows(&mut words);
    assert_eq!(qualified_name, expected_qualified_name);

    let mut implicit = Positions::default();
    let expected_implicit = Positions(vec![contracts::node(0); 173]);
    assert_ne!(implicit, expected_implicit);
    projection(service, &mut file, &mut implicit).implicit_symbol_rows(&mut words);
    assert_eq!(implicit, expected_implicit);

    let read = contracts::model_builder(QuietKit).read(&mut file, ModelPart::Resolution);
    let at = Position::from(8);
    assert_eq!(service.own_count(read), Position::from(9));
    let occurrence = contracts::node(8);
    assert_eq!(service.node(read, at), occurrence);
    let span = ByteSpan {
        start: Offset::from(12),
        end: Offset::from(13),
    };
    assert_eq!(service.span_at(read, at), span);
    assert_eq!(service.scope_row(read, at), ScopeRowMatch::NotScope);
    let mut path = QualifiedPath::default();
    assert_eq!(
        service.qualify(read.model, at, &mut path),
        super::types::NameProvenance::Local
    );
    let target = Symbol::from(0);
    let expected_ref = ReferenceRowMatch::Row(ReferenceRow {
        occurrence,
        owner: contracts::node(0),
        target,
        file: FileId::from(0),
        span,
    });
    assert_eq!(
        service.reference_row(read, &mut words, &mut path, at),
        expected_ref
    );
    let (labels, expected_name) = local_name(occurrence, span);
    assert_eq!(
        service.qualified_name_row(read, &mut words, labels, &mut path, at),
        expected_name
    );
    let mut known = FactWords::default();
    let expected = ResolvesRowMatch::Row(ResolvesRow {
        occurrence,
        owner: contracts::node(0),
        definition: contracts::node(5),
        name: target,
        file: FileId::from(0),
        span,
    });
    assert_eq!(
        service.resolves_row(read, &mut words, &mut known, at, ResolutionSource::Built),
        expected
    );
    assert_eq!(
        service.resolves_row(read, &mut words, &mut known, at, ResolutionSource::Single),
        expected
    );
}

#[test]
fn succeeds() {
    let lookups = contracts::model_lookups(contracts::scopes(), QuietKit);
    let vocabulary = LexicalVocabulary {
        cells: ryo_provider_fixtures::cells(QuietKit),
        batch: contracts::spelling(),
        origins: crate::domain::unresolved_names::factory::new(
            ryo_provider_fixtures::terms(QuietKit),
            QuietKit,
        ),
        builtins: crate::domain::qualification::factory::new(
            crate::domain::qualification::constants::BUILTINS,
            QuietKit,
        ),
    };
    check(&super::factory::new(
        Arc::new(contracts::model_builder(QuietKit)),
        contracts::scopes(),
        contracts::spelling(),
        contracts::nodes(),
        lookups.resolution,
        vocabulary,
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    qualified_names_use_the_worker_recorder();
    unknown_path_in_the_qualified_name_reader();
    single_resolution_works_before_the_resolution_pass();
}

/// A selected leaf is timed once for the unresolved expression and never for the builtin.
fn unknown_path_in_the_qualified_name_reader() {
    const POINT: &str = "ryo_python::domain::unresolved_names::service::OriginSymbols.unknown_path";
    let point = PointProbe::new(POINT);
    let service = contracts::lexical_facts(
        contracts::spelling(),
        contracts::nodes(),
        &contracts::model_lookups(contracts::scopes(), point.worker().at_point(POINT)),
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(point.storage()),
        &FrozenDictionary::default(),
    );
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module("ExceptionGroup\ndynamic\n", fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut graph = indexed.view(&mut fixture, FileId::from(0));
    let mut storage = FillBuffers::default();
    let mut file = graph.projection("ExceptionGroup\ndynamic\n", &mut storage);
    let mut rows = Positions::default();
    point
        .verify_once(|| projection(&*service, &mut file, &mut rows).qualified_name_rows(&mut words))
        .expect("one unknown path");
    assert_eq!(
        rows,
        Positions(vec![contracts::node(2), contracts::node(4)])
    );
}

/// A keyed lookup does not require the whole-file resolution pass.
fn single_resolution_works_before_the_resolution_pass() {
    let service = contracts::lexical_facts(
        contracts::spelling(),
        contracts::nodes(),
        &contracts::model_lookups(contracts::scopes(), QuietKit),
    );
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut graph = indexed.view(&mut fixture, FileId::from(0));
    let mut storage = FillBuffers::default();
    let mut file = graph.projection(REBIND, &mut storage);
    let read = contracts::model_builder(QuietKit).read(&mut file, ModelPart::Lexical);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut known = FactWords::default();
    let at = Position::from(8);
    assert_eq!(read.model.resolution.resolved, Vec::<Position>::new());
    assert_eq!(
        service.resolves_row(read, &mut words, &mut known, at, ResolutionSource::Built),
        ResolvesRowMatch::Unresolved
    );
    let ResolvesRowMatch::Row(row) =
        service.resolves_row(read, &mut words, &mut known, at, ResolutionSource::Single)
    else {
        panic!("second definition");
    };
    assert_eq!(
        (row.occurrence, row.definition),
        (contracts::node(8), contracts::node(5))
    );
    assert_eq!(read.model.resolution.resolved, Vec::<Position>::new());
}

/// Bind each requested sink to the fixture's in-progress model.
fn projection<'a, 'f, S, Out>(
    service: &'a S,
    file: &'a mut PythonFile<'f>,
    rows: &'a mut Out,
) -> S::Projection<'a, 'f, Out>
where
    S: LexicalFactsServicePort,
{
    S::Projection::from((service, file, rows))
}
