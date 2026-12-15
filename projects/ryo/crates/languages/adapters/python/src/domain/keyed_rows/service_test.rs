//! Unit tests for the `keyed_rows` service.
use super::interface::KeyedRowsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::FindName;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_names::types::{NameCode, NameTable};
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::service::ModelViewService;
use crate::domain::model_view::types::ModelPart;
use crate::domain::node::service::NodeService;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::fixtures::contracts::{Positions, REBIND};
use crate::outbound::syntax::fixtures::model_view;
use crate::outbound::syntax::fixtures::model_view::{IndexedModel, ModelFixture};
use ryo_language::{
    BindingReadRow, CellWord, Cells as _, CellsService, Dictionaries, FileId, FrozenDictionary,
    Instruments, Missing, NameText, Position, ReportText, Rows, ScopeRow, TextBytes, TextId,
};
use ryo_replay::PointProbe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Minimal collector for keyed rows.
struct KeyedSink<T>(Vec<T>);

impl<T> Rows<T> for KeyedSink<T> {
    fn write(&mut self, row: T) {
        self.0.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _cause: ReportText<'_>, _missing: Missing) {}
}

type Input = &'static str;
type Value = usize;
type Failure = ();

/// Case rows checking keyed `scope_rows_of` lookup on the module root.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("module_root_key_emits_one_scope_row"),
    word: Word::Succeeds,
    input: || "def f():\n    return 1\n",
    expect: Expect::Value(1_usize),
}];

/// Compose a keyed reader with the requested name index and recorder.
fn reader(
    names: impl FindName + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> Arc<impl KeyedRowsServicePort> {
    let lookups = crate::factory::model_lookups(ModelLexicalService, instruments);
    crate::factory::semantic_rows(
        crate::domain::model_names::factory::new(
            ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        NodeService,
        crate::factory::lexical_facts(
            crate::domain::model_names::factory::new(
                ModelNamesService,
                ryo_language::testing::dictionaries::factory::new(QuietKit),
                QuietKit,
            ),
            NodeService,
            &lookups,
        ),
        names,
        &lookups,
    )
    .1
}

/// Queries `KeyedRowsService::scope_rows_of` for the module scope key.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit));
    let mut count = 0_usize;
    model_view::viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let file_id = view.semantics(ModelPart::Lexical).file;
        let key = CellWord::from(u64::from(
            CellsService.node_id(file_id, Position::from(0_u32)),
        ));
        let mut sink = KeyedSink::<ScopeRow>(Vec::new());
        reader(ModelNamesService, QuietKit).scope_rows_of(view, key, &mut sink);
        count = sink.0.len();
    });
    count
}

/// Look up the spelling in source order without consulting the production hash index.
#[derive(Clone, Default)]
struct LinearIndex(Arc<AtomicUsize>);

impl FindName for LinearIndex {
    fn find(&self, table: &NameTable, text: NameText<'_>) -> Option<NameCode> {
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0);
        table.entries.iter().enumerate().find_map(|(index, entry)| {
            let start = usize::try_from(u32::from(entry.start)).expect("name start fits");
            let end = usize::try_from(u32::from(entry.end)).expect("name end fits");
            (table.texts.0.get(start..end) == Some(<&str>::from(text)))
                .then(|| NameCode(u32::try_from(index).expect("small name table")))
        })
    }
}

/// Only the valid spelling reaches the selected index. All requests enter the worker's clock.
fn check_index(names: impl FindName + Clone + Send + Sync + 'static) {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::keyed_rows::service::KeyedRowsService.binding_read_rows_of"
    ));
    let service = reader(names, point.worker());
    model_view::viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        "x = 1\ny = x\n",
        FileId::from(0_u32),
        &mut |view| {
            let mut words = Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(point.storage()),
                &FrozenDictionary::default(),
            );
            let key = |id: TextId| CellWord::from(u64::from(u32::from(id)));
            let valid = key(Dictionaries::intern(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
                &mut words,
                TextBytes::from(b"x".as_slice()),
            ));
            let invalid = key(Dictionaries::intern(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
                &mut words,
                TextBytes::from(b"x\xff".as_slice()),
            ));
            for (text, expected) in [(invalid, 0), (CellWord::from(u64::MAX), 0), (valid, 1)] {
                let mut rows = KeyedSink::<BindingReadRow>(Vec::new());
                point
                    .verify_once(|| service.binding_read_rows_of(view, &mut words, text, &mut rows))
                    .expect("one lookup on the worker");
                for row in &rows.0 {
                    assert_eq!(u64::from(u32::from(row.name)), u64::from(valid));
                    assert_eq!(
                        (u32::from(row.span.start), u32::from(row.span.end)),
                        (10, 11)
                    );
                }
                assert_eq!(rows.0.len(), expected);
            }
        },
    );
}

/// Check the second definition, its predecessor and the read following both assignments.
fn check(service: &impl KeyedRowsServicePort) {
    let mut fixture = ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit));
    let parsed = model_view::module(REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let mut words = Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );

    let key = |at| CellWord::from(u64::from(contracts::node(at)));
    let name = CellWord::from(u64::from(u32::from(Dictionaries::intern(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &mut words,
        TextBytes::from(b"x".as_slice()),
    ))));

    let expected_scope = Positions(vec![contracts::node(0)]);
    let mut scope = Positions::default();
    assert_ne!(scope, expected_scope);
    service.scope_rows_of(&mut file, key(0), &mut scope);
    assert_eq!(scope, expected_scope);

    let expected_reference = Positions(vec![contracts::node(8)]);
    let mut reference = Positions::default();
    assert_ne!(reference, expected_reference);
    service.reference_rows_of(&mut file, &mut words, key(8), &mut reference);
    assert_eq!(reference, expected_reference);

    let expected_resolves = Positions(vec![contracts::node(5)]);
    let mut resolves = Positions::default();
    assert_ne!(resolves, expected_resolves);
    service.resolves_rows_of(&mut file, &mut words, key(8), &mut resolves);
    assert_eq!(resolves, expected_resolves);

    let expected_binding_read = Positions(vec![contracts::node(8)]);
    let mut binding_read = Positions::default();
    assert_ne!(binding_read, expected_binding_read);
    service.binding_read_rows_of(&mut file, &mut words, name, &mut binding_read);
    assert_eq!(binding_read, expected_binding_read);

    let expected_binding_shadow = Positions(vec![contracts::node(5)]);
    let mut binding_shadow = Positions::default();
    assert_ne!(binding_shadow, expected_binding_shadow);
    service.binding_shadow_rows_of(&mut file, &mut words, key(5), &mut binding_shadow);
    assert_eq!(binding_shadow, expected_binding_shadow);

    let expected_lookup_scope = Positions(vec![contracts::node(0)]);
    let mut lookup_scope = Positions::default();
    assert_ne!(lookup_scope, expected_lookup_scope);
    service.lookup_scope_rows_of(&mut file, &mut words, key(8), &mut lookup_scope);
    assert_eq!(lookup_scope, expected_lookup_scope);
}

#[test]
fn succeeds() {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    let facts = crate::factory::lexical_facts(
        crate::domain::model_names::factory::new(
            ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        NodeService,
        &lookups,
    );
    let lookup = Arc::new(crate::domain::lookup_path::factory::new(
        crate::domain::model_names::factory::new(
            ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        ModelLexicalService,
        Arc::clone(&facts),
        lookups.declarations,
        lookups.definitions,
        QuietKit,
    ));
    let bindings = Arc::new(crate::domain::binding_facts::factory::new(
        crate::domain::model_names::factory::new(
            ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        ModelLexicalService,
        Arc::clone(&facts),
        Arc::clone(&lookup),
        QuietKit,
    ));
    check(&super::factory::new(
        NodeService,
        facts,
        bindings,
        lookup,
        ModelNamesService,
        ModelViewService,
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    let scan = LinearIndex::default();
    check_index(ModelNamesService);
    assert_eq!(scan.0.load(Ordering::SeqCst), 0);
    check_index(scan.clone());
    assert_eq!(scan.0.load(Ordering::SeqCst), 1);
}
