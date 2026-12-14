//! Unit tests for the `keyed_rows` service.

use super::interface::KeyedRows as _;
use super::service::KeyedRowsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    BindingReadRow, CellWord, Cells as _, CellsService, FileId, FrozenDictionary, Intern as _,
    Missing, Position, ReportText, Rows, ScopeRow, TextBytes,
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

/// Queries `KeyedRowsService::scope_rows_of` for the module scope key.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut count = 0_usize;
    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let file_id = view.semantics(ModelPart::Lexical).file;
        let key = CellWord::from(u64::from(
            CellsService.node_id(file_id, Position::from(0_u32)),
        ));
        let mut sink = KeyedSink::<ScopeRow>(Vec::new());
        KeyedRowsService::new(
            crate::domain::node::service::NodeService,
            crate::fixtures::contract::QuietKit,
        )
        .scope_rows_of(view, key, &mut sink);
        count = sink.0.len();
    });
    count
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    viewed(
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(
            crate::fixtures::contract::QuietKit,
        )),
        "x = 1\ny = x\n",
        FileId::from(0_u32),
        &mut |view| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let key = |id: ryo_language::TextId| CellWord::from(u64::from(u32::from(id)));
            let valid = key(words.intern(TextBytes::from(b"x".as_slice())));
            let invalid = key(words.intern(TextBytes::from(b"x\xff".as_slice())));
            for (text, expected) in [(invalid, 0), (CellWord::from(u64::MAX), 0), (valid, 1)] {
                let mut rows = KeyedSink::<BindingReadRow>(Vec::new());
                KeyedRowsService::new(
                    crate::domain::node::service::NodeService,
                    crate::fixtures::contract::QuietKit,
                )
                .binding_read_rows_of(view, &mut words, text, &mut rows);
                assert_eq!(rows.0.len(), expected);
            }
        },
    );
}
