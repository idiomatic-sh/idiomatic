//! Unit tests for the `keyed_rows` service.

use super::interface::KeyedRows as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_names::interface::FindName;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::walking::{whole_demand, with_parsed};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    BindingReadRow, CellWord, Cells as _, CellsService, FileId, FrozenDictionary, Intern as _,
    Missing, Position, ReportText, Rows, ScopeRow, TextBytes,
};
use ryo_language::{
    ColumnNumber, Demand, FactAnswer, FactSource as _, FileSources as _, FillExtent, Relation,
    WalkFiles,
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

/// Substitute the name lookup independently of whole-file reading.
struct NoNames;
impl FindName for NoNames {
    fn find(
        &self,
        _: &crate::domain::model_names::types::NameTable,
        _: ryo_language::NameText<'_>,
    ) -> Option<crate::domain::model_names::types::NameCode> {
        None
    }
}

/// Ask the registered worker for the name just emitted by its whole-file reader.
fn selected_read_count(names: impl FindName + Send + Sync + 'static) -> usize {
    let walk = crate::build_walk(
        crate::settings::parser_settings::value::PythonParserSettings::default(),
        QuietKit,
        names,
    );
    let mut count = None;
    with_parsed(&walk, "x = 1\ny = x\n", |file| {
        let sources = WalkFiles::new(&walk, &QuietKit);
        let mut facts = sources.file_source(file);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut whole = ColumnSink::default();
        let relation = Relation::BindingRead;
        let success = facts.fill(relation, &whole_demand(relation), &mut words, &mut whole);
        assert!(matches!(success, FactAnswer::Answered(_)));
        let Some([key]) = whole.columns.get(1).map(Vec::as_slice) else {
            panic!("expected one name read from the complete file");
        };
        let mut keyed = ColumnSink::default();
        let demand = Demand::Key {
            column: ColumnNumber::from(1_u32),
            key: *key,
        };
        assert_eq!(
            facts.fill(relation, &demand, &mut words, &mut keyed),
            FactAnswer::Answered(FillExtent::Asked)
        );
        count = Some(keyed.columns.first().map_or(0, Vec::len));
    });
    let Some(rows) = count else {
        panic!("fixture was not visited")
    };
    rows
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
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut count = 0_usize;
    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let file_id = view.semantics(ModelPart::Lexical).file;
        let key = CellWord::from(u64::from(
            CellsService.node_id(file_id, Position::from(0_u32)),
        ));
        let mut sink = KeyedSink::<ScopeRow>(Vec::new());
        crate::semantic_rows(crate::lexical_facts(QuietKit), ModelNamesService, QuietKit)
            .scope_rows_of(view, key, &mut sink);
        count = sink.0.len();
    });
    count
}

#[test]
fn succeeds() {
    assert_eq!(selected_read_count(ModelNamesService), 1);
    assert_eq!(selected_read_count(NoNames), 0);
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    viewed(
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit)),
        "x = 1\ny = x\n",
        FileId::from(0_u32),
        &mut |view| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let key = |id: ryo_language::TextId| CellWord::from(u64::from(u32::from(id)));
            let valid = key(words.intern(TextBytes::from(b"x".as_slice())));
            let invalid = key(words.intern(TextBytes::from(b"x\xff".as_slice())));
            let reader =
                crate::semantic_rows(crate::lexical_facts(QuietKit), ModelNamesService, QuietKit);
            for (text, expected) in [(invalid, 0), (CellWord::from(u64::MAX), 0), (valid, 1)] {
                let mut rows = KeyedSink::<BindingReadRow>(Vec::new());
                reader.binding_read_rows_of(view, &mut words, text, &mut rows);
                assert_eq!(rows.0.len(), expected);
            }
        },
    );
}
