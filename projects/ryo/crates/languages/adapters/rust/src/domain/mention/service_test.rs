//! Unit tests for Rust's `mention` named relation: walks `tests/fixtures/relations/mention/input.rs`
//! and additional positive/negative scenarios (plain identifiers, attribute token trees,
//! `macro_rules!` bodies, nested token trees, raw identifiers, item-position macros, and nested
//! owners) via `FactSource::named`, checking 5-column layout and exact build-139 parity.
use super::constants::MENTION;
use super::interface::MentionServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::RustFile;
use crate::domain::model::types::ReadIndexes;
use crate::domain::syntax::types as syntax_types;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::decode::Cell;
use crate::fixtures::{contract, contracts};
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use ryo_language::CellKind;
use ryo_language::ChildOrdinal;
use ryo_language::Count;
use ryo_language::Diagnostic;
use ryo_language::FileId;
use ryo_language::Flags;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::KindBits;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Children;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::element_reads::types::FirstToken;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::{
    NamedFillServicePort as _, WorkerFactsServicePort as _,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

/// Mention input fixture bytes.
const INPUT: &str = include_str!("../../../tests/fixtures/relations/mention/input.rs");

/// Visitor invoking `FactSource::named` for `&MENTION`.
struct MentionVisitor<'a, W, D> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Dictionary for this file's named relation.
    dictionaries: D,
    /// Source bytes being walked.
    source: &'a [u8],
    /// Display path for decoded cells.
    shown: &'a str,
    /// Expected column kinds of `MENTION`.
    kinds: Vec<CellKind>,
    /// Decoded rows returned by `mention`.
    rows: Vec<Vec<Cell>>,
    /// Number of columns written.
    columns: usize,
    /// Status returned by `named`.
    complete: bool,
}

impl<D: Dictionaries<Instruments = CountingKit>, W: Fillers<Instruments = CountingKit>>
    ParsedVisitServicePort<W> for MentionVisitor<'_, W, D>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(self.worker.instruments().clone()),
                self.worker.instruments().clone(),
            ),
            self.worker.instruments().clone(),
        );
        let bound = fixtures::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = self.dictionaries.layer(&FrozenDictionary::default());
        let mut sink = ColumnSink::default();
        let results = fixtures::bind_named(&mut facts, &mut [&mut sink]).named(NamedRequest {
            relations: &[&MENTION],
            words: &mut words,
        });
        self.complete = matches!(results.0.as_slice(), [Ok(FileRows::Complete)]);
        self.columns = sink.columns.len();
        let lookup = words;
        self.rows =
            contract::decode_columns(&sink, &self.kinds, &lookup, self.source, self.shown, &[]);
    }
}

/// Walks `source` and returns `(complete, column_count, decoded_rows)` for `&MENTION`.
fn run_mention(shown: &str, source: &str) -> (bool, usize, Vec<Vec<Cell>>) {
    let kit = CountingKit {
        point: Some("ryo_rust::domain::mention::service::MentionService.fill".into()),
        ..CountingKit::default()
    };
    let instance = contracts::walk_with(kit.clone());
    let request = WalkRequest {
        path: SourcePath::from(shown),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.as_bytes()),
        fields: FieldRequest::Wanted,
    };
    let mut scratch = instance.parser_scratch();
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone()));
    let tree = TreeRead::writer(&mut file_tree, Count(syntax_types::kinds().count()));
    let mut visitor = MentionVisitor {
        worker: &instance,
        dictionaries: ryo_provider_fixtures::dictionaries(kit.clone()),
        source: source.as_bytes(),
        shown,
        kinds: MENTION.columns.iter().map(|col| col.kind).collect(),
        rows: Vec::new(),
        columns: 0,
        complete: false,
    };
    let walk_res = walk(&instance, tree, &mut scratch, &mut visitor, request);
    assert_eq!(walk_res, Ok(()));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    (visitor.complete, visitor.columns, visitor.rows)
}

/// Extracts sorted target names from decoded `mention` rows (column 2).
fn target_names(rows: &[Vec<Cell>]) -> Vec<String> {
    let mut names: Vec<String> = rows
        .iter()
        .filter_map(|row| match row.get(2) {
            Some(Cell::Name(text)) => Some(text.clone()),
            _ => None,
        })
        .collect();
    names.sort();
    names
}

/// Scenarios for `mention`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Compare the selected syntax reader with the production worker.
    Injected,
    /// Walks `tests/fixtures/relations/mention/input.rs` and compares every column and row.
    Fixture,
    /// Negative case: ordinary identifiers outside any `TokenTree` produce zero `mention` rows.
    NonMacroIdentifiersOmitted,
    /// Attribute token trees (`#[derive(Debug)]`, `#[cfg(feature = "x")]`) match build-139 parity.
    AttributeTokenTrees,
    /// `macro_rules!` bodies emit every `Ident` directly inside a `TokenTree` (build-139 parity).
    MacroRulesBody,
    /// Nested token trees, raw identifier `r#type`, item-position macro, and nested owners.
    NestedRawAndItemPosition,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

/// Case table for `mention`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("detached_identifiers_do_not_produce_mentions"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("a_row_is_5_numbers_in_column_order"),
        word: Word::Succeeds,
        input: || Scenario::Fixture,
        expect: Expect::Value("complete,5,matched"),
    },
    Case {
        name: CaseName("ordinary_identifiers_outside_token_trees_emit_no_mentions"),
        word: Word::Succeeds,
        input: || Scenario::NonMacroIdentifiersOmitted,
        expect: Expect::Value("empty"),
    },
    Case {
        name: CaseName("attribute_token_trees_emit_direct_ident_mentions"),
        word: Word::Succeeds,
        input: || Scenario::AttributeTokenTrees,
        expect: Expect::Value("attrs_matched"),
    },
    Case {
        name: CaseName("macro_rules_body_emits_token_tree_ident_mentions"),
        word: Word::Succeeds,
        input: || Scenario::MacroRulesBody,
        expect: Expect::Value("macro_rules_matched"),
    },
    Case {
        name: CaseName("nested_token_trees_raw_ident_item_macro_and_nested_owner"),
        word: Word::Succeeds,
        input: || Scenario::NestedRawAndItemPosition,
        expect: Expect::Value("nested_matched"),
    },
];

/// Runs `mention` scenarios without leaking heap allocations.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::Injected => detached_identifiers_do_not_produce_mentions(),
        Scenario::Fixture => {
            let (complete, columns, rows) = run_mention("mention/input.rs", INPUT);
            let mut expected = crate::fixtures::relation_fixture("mention").rows;
            expected.sort();
            if complete && columns == 5 && rows == expected {
                "complete,5,matched"
            } else {
                "mismatch"
            }
        }
        Scenario::NonMacroIdentifiersOmitted => {
            let (complete, columns, rows) = run_mention(
                "plain.rs",
                "struct Foo { x: i32 }\nfn bar(val: Foo) -> i32 { let y = val.x; y }\n",
            );
            if complete && columns == 5 && rows.is_empty() {
                "empty"
            } else {
                "unexpected"
            }
        }
        Scenario::AttributeTokenTrees => {
            let (complete, columns, rows) = run_mention(
                "attrs.rs",
                "#[derive(Debug, Clone)]\n#[cfg(feature = \"x\")]\nstruct S;\n",
            );
            let names = target_names(&rows);
            // In ra_ap_syntax, `#[derive(Debug, Clone)]` parses its argument list as `TokenTree`
            // (emitting `Clone` and `Debug`), while `#[cfg(feature = "x")]` parses as `CfgMeta` /
            // `KeyValueMeta` rather than `TokenTree` — exact build-139 parity.
            if complete && columns == 5 && names == vec!["Clone", "Debug"] {
                "attrs_matched"
            } else {
                "mismatch"
            }
        }
        Scenario::MacroRulesBody => {
            let (complete, columns, rows) = run_mention(
                "rules.rs",
                "macro_rules! m {\n    ($x:ident) => { $x + helper };\n}\n",
            );
            let names = target_names(&rows);
            if complete && columns == 5 && names == vec!["helper", "ident", "x", "x"] {
                "macro_rules_matched"
            } else {
                "mismatch"
            }
        }
        Scenario::NestedRawAndItemPosition => {
            let (complete, columns, rows) = run_mention(
                "nested.rs",
                "top_macro!(item_arg);\nmod inner {\n    fn outer() {\n        fn inner_fn() {\n            foo!(r#type, (nested_arg));\n        }\n    }\n}\n",
            );
            let names = target_names(&rows);
            // Distinct owners: `item_arg` is owned by SourceFile (node 0), while `r#type` and `nested_arg`
            // are owned by `inner_fn` (not `outer`, not `SourceFile`).
            let owners: Vec<u32> = rows
                .iter()
                .filter_map(|row| match row.get(1) {
                    Some(Cell::Node(owner)) => Some(*owner),
                    _ => None,
                })
                .collect();
            let distinct_owners = owners.iter().copied().collect::<BTreeSet<_>>();
            if complete
                && columns == 5
                && names == vec!["item_arg", "nested_arg", "r#type"]
                && distinct_owners.len() == 2
                && distinct_owners.contains(&0)
            {
                "nested_matched"
            } else {
                "mismatch"
            }
        }
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
        contracts::scopes(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Treat all elements as their own parents so identifiers cannot have a token-tree parent.
struct Detached<E>(E);

impl<E: ElementReads> ElementReads for Detached<E> {
    fn children<'e>(&self, elements: &'e Elements, parent: Position) -> Children<'e> {
        self.0.children(elements, parent)
    }
    fn diagnostic_count(&self, elements: &Elements) -> Count {
        self.0.diagnostic_count(elements)
    }
    fn diagnostics<'e>(&self, elements: &'e Elements) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        self.0.diagnostics(elements)
    }
    fn end_at(&self, elements: &Elements, position: Position) -> Offset {
        self.0.end_at(elements, position)
    }
    fn end_of(&self, elements: &Elements) -> Position {
        self.0.end_of(elements)
    }
    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        self.0.first_token_text(elements, of)
    }
    fn flags_at(&self, elements: &Elements, at: Position) -> Flags {
        self.0.flags_at(elements, at)
    }
    fn kind_at(&self, elements: &Elements, position: Position) -> KindBits {
        self.0.kind_at(elements, position)
    }
    fn last_at(&self, elements: &Elements, at: Position) -> Position {
        self.0.last_at(elements, at)
    }
    fn ordinal_at(&self, elements: &Elements, at: Position) -> ChildOrdinal {
        self.0.ordinal_at(elements, at)
    }
    fn parent_at(&self, _: &Elements, at: Position) -> Position {
        at
    }
    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position> {
        self.0.positions(elements)
    }
    fn start_at(&self, elements: &Elements, position: Position) -> Offset {
        self.0.start_at(elements, position)
    }
    fn text_at(&self, elements: &Elements, at: Position) -> Symbol {
        self.0.text_at(elements, at)
    }
}

fn detached_identifiers_do_not_produce_mentions() -> Value {
    let service = super::factory::new(
        QuietKit,
        contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
        contracts::scopes(QuietKit),
    );
    check(&service);
    "selected"
}
fn check(service: &impl MentionServicePort) {
    let piece =
        crate::scripted_tree!(SourceFile { TokenTree { LParen("("),Ident("target"),RParen(")") } });
    let (mut elements, mut symbols, text) =
        crate::outbound::syntax::fixtures::script::table_of(&piece);
    let mut file = RustFile {
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());

    let selected = super::factory::new(
        QuietKit,
        contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        Detached(ryo_language::author::concepts::element_reads::factory::new(
            QuietKit,
        )),
        ryo_provider_fixtures::cells(QuietKit),
        contracts::scopes(QuietKit),
    );
    let baseline = service.fill(&mut file, &mut words).count();
    assert_eq!(baseline, 1);
    assert_eq!(selected.fill(&mut file, &mut words).count(), 0);
}

fn walk<W, T, V>(
    worker: &W,
    tree: &mut T,
    scratch: &mut W::Scratch,
    visit: &mut V,
    request: WalkRequest<'_>,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort,
    T: TreeRead,
    V: ParsedVisitServicePort<W>,
{
    W::UseCase::from((worker, tree, scratch, visit)).walk(request)
}
