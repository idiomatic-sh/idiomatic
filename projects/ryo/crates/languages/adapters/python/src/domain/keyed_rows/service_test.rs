//! Unit tests for the `keyed_rows` service.

use super::interface::KeyedRowsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_names::interface::FindName;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_names::types::{NameCode, NameTable};
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::domain::node::service::NodeService;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    BindingReadRow, CellWord, Cells as _, CellsService, FileId, FrozenDictionary, Intern as _,
    Missing, Position, ReportText, Rows, ScopeRow, TextBytes,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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
    instruments: impl ryo_language::Instruments,
) -> impl KeyedRowsServicePort {
    super::factory::new(
        NodeService,
        crate::factory::lexical_facts(NodeService, QuietKit),
        crate::fixtures::contracts::bindings(),
        crate::fixtures::contracts::lookup(),
        names,
        crate::domain::model_view::service::ModelViewService,
        instruments,
    )
}

/// Queries `KeyedRowsService::scope_rows_of` for the module scope key.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut count = 0_usize;
    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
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

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    let scan = LinearIndex::default();
    check_index(ModelNamesService);
    assert_eq!(scan.0.load(Ordering::SeqCst), 0);
    check_index(scan.clone());
    assert_eq!(scan.0.load(Ordering::SeqCst), 1);
}

/// Look up the spelling in source order without consulting the production hash index.
#[derive(Clone, Default)]
struct LinearIndex(Arc<AtomicUsize>);

impl FindName for LinearIndex {
    fn find(&self, table: &NameTable, text: ryo_language::NameText<'_>) -> Option<NameCode> {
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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::keyed_rows::service::KeyedRowsService.binding_read_rows_of"
    ));
    let service = reader(names, point.worker());
    viewed(
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit)),
        "x = 1\ny = x\n",
        FileId::from(0_u32),
        &mut |view| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(point.storage()),
                &FrozenDictionary::default(),
            );
            let key = |id: ryo_language::TextId| CellWord::from(u64::from(u32::from(id)));
            let valid = key(words.intern(TextBytes::from(b"x".as_slice())));
            let invalid = key(words.intern(TextBytes::from(b"x\xff".as_slice())));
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
