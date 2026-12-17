//! Keyed-fill equivalence checks against whole fills.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model::interface::ModelServicePort as _;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;

use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::rendering::interface::RenderingServicePort;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::{contract as walking, contracts};
use crate::inbound::use_cases::walk::fixtures::DirectFile;
use crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::ModelFixture;
use crate::types::PythonWalk;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::PartialRows;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

/// Mode of a keyed-fill equivalence check.
#[derive(Clone, Copy, Debug)]
enum KeyCheck {
    /// Every declared key column of `relation` matches whole fill across fixtures.
    Relation(Relation),
    /// Filling an undeclared key column falls back cleanly to whole fill.
    Undeclared,
}

/// Converts column-major cells into sorted row tuples of raw words.
fn rows_of(raw: &ColumnSink) -> Vec<Vec<u64>> {
    let row_count = raw.columns.first().map_or(0_usize, Vec::len);
    let mut rows: Vec<Vec<u64>> = (0..row_count)
        .map(|row| {
            raw.columns
                .iter()
                .map(|col| col.get(row).copied().map_or(0_u64, u64::from))
                .collect()
        })
        .collect();
    rows.sort_unstable();
    rows
}

/// Builds a keyed `Demand` asking for all columns matching `(col_idx, key)`.
fn key_demand(col_idx: usize, key: u64) -> Demand {
    Demand::Key {
        column: ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX)),
        key: CellWord::from(key),
    }
}

/// Visitor comparing keyed fills against whole fills on one walked file.
struct KeyChecker<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Fixture path for diagnostics.
    path: &'a str,
    /// Check mode.
    asked: KeyCheck,
    /// Shared words dictionary.
    words: &'a mut Dictionary,
    /// Accumulated mismatch messages.
    faults: &'a mut Vec<String>,
}

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for KeyChecker<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = contracts::policies(QuietKit);
        let bound = contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        match self.asked {
            KeyCheck::Relation(relation) => {
                let mut whole = ColumnSink::default();
                let demand = walking::whole_demand(relation);
                let answer = contracts::fill(&mut facts, relation, &demand, self.words, &mut whole);
                if matches!(answer, FactAnswer::Refused(_)) {
                    return;
                }
                let expected = rows_of(&whole);
                for (column, place, _) in walking::declared_keys(relation) {
                    let mut distinct: Vec<u64> = whole
                        .columns
                        .get(place)
                        .map(|col| col.iter().copied().map(u64::from).collect())
                        .unwrap_or_default();
                    distinct.sort_unstable();
                    distinct.dedup();
                    let mut combined: Vec<Vec<u64>> = Vec::new();
                    for key in distinct {
                        let mut by_key = ColumnSink::default();
                        let kd = key_demand(place, key);
                        let _unused =
                            contracts::fill(&mut facts, relation, &kd, self.words, &mut by_key);
                        combined.extend(rows_of(&by_key));
                    }
                    combined.sort_unstable();
                    if combined != expected {
                        self.faults.push(format!(
                            "{}: {column:?} keyed rows ({}) != whole ({})",
                            self.path,
                            combined.len(),
                            expected.len()
                        ));
                    }
                }
            }
            KeyCheck::Undeclared => {
                let mut whole = ColumnSink::default();
                let demand = walking::whole_demand(Relation::TokenLink);
                let _unused = contracts::fill(
                    &mut facts,
                    Relation::TokenLink,
                    &demand,
                    self.words,
                    &mut whole,
                );
                let key = whole
                    .columns
                    .get(2_usize)
                    .and_then(|col| col.first().copied())
                    .map_or(0_u64, u64::from);
                let mut by_key = ColumnSink::default();
                let kd = key_demand(2_usize, key);
                let told = contracts::fill(
                    &mut facts,
                    Relation::TokenLink,
                    &kd,
                    self.words,
                    &mut by_key,
                );
                let ok_extent = matches!(
                    told,
                    FactAnswer::Answered(FillExtent::Whole) | FactAnswer::Partial(_)
                );
                if !ok_extent || rows_of(&by_key) != rows_of(&whole) {
                    self.faults.push(format!(
                        "{}: undeclared key answered {told:?} or row mismatch",
                        self.path
                    ));
                }
            }
        }
    }
}

/// Runs keyed-fill equivalence checks across a representative fixture slice.
fn check_keys(asked: KeyCheck) -> Result<String, WalkError> {
    match asked {
        KeyCheck::Relation(Relation::ConstantKey) => check_class_refusal(
            Relation::ConstantKey,
            "insufficient memory to retain all keys",
        ),
        KeyCheck::Relation(Relation::ExpressionShape) => check_class_refusal(
            Relation::ExpressionShape,
            "insufficient memory to retain all shapes",
        ),
        KeyCheck::Relation(_) | KeyCheck::Undeclared => {}
    }
    let walk = contracts::walk();
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
    );
    let mut words = match walking::walk_words(&walk) {
        Ok(words) => words,
        Err(_error) => return Err(WalkError::Library),
    };
    let mut faults = Vec::new();
    for (path, bytes) in model_view::fixture_sources()
        .map_err(|_unread| WalkError::Library)?
        .into_iter()
        .take(60_usize)
    {
        Dictionaries::clear(&ryo_provider_fixtures::dictionaries(QuietKit), &mut words);
        let mut checker = KeyChecker {
            worker: &walk,
            path: &path,
            asked,
            words: &mut words,
            faults: &mut faults,
        };
        walking::walked_with(
            &walk,
            "input.py",
            &bytes,
            &mut table,
            &mut scratch,
            &mut checker,
        )?;
    }
    Ok(faults.join("\n"))
}

/// Dispatch through the real worker and keep every emitted column, including partial fills.
fn class_fill<U, Lit>(
    reader: &PythonWalk<
        QuietKit,
        impl FillsServicePort<QuietKit>,
        U,
        Lit,
        impl NodeServicePort + Clone + Send + Sync + 'static,
        impl SyntaxServicePort + Send + Sync + 'static,
        impl RenderingServicePort<Instruments = QuietKit> + Send + Sync + 'static,
    >,
    file: &mut DirectFile<'_>,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
) -> (FactAnswer, ColumnSink)
where
    U: IndentRegionServicePort + Send + Sync + 'static,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
{
    let mut sink = ColumnSink::default();
    let policies = contracts::policies(QuietKit);
    let bound = contracts::bind(&policies, reader);
    let mut facts = bound.open(file);
    let answer = contracts::fill(&mut facts, relation, demand, words, &mut sink);
    (answer, sink)
}

/// Even when populated slots remain in a refused table, neither fill may expose them.
/// The next file pass must again produce exactly the complete row in both demand modes.
fn check_class_refusal(relation: Relation, reason: &str) {
    let source = "1\n";
    let walk = contracts::indexed();
    let mut buffers = FillBuffers::default();
    let mut visits = 0_usize;
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0_u32),
        &mut |view| {
            visits = visits.saturating_add(1);
            let target = view.model.target;
            let mut file = DirectFile {
                indexed: PythonFile {
                    syntax: SyntaxFile {
                        table: view.table,
                        nodes: view.tree.nodes,
                        tree: view.tree,
                        text: NameText::from(source),
                        file: view.file,
                        completeness: Wholeness {
                            syntax: SyntaxCompleteness::Complete,
                            lexical: SyntaxCompleteness::Complete,
                        },
                    },
                    target,
                    model: view.model,
                    built: Built::default(),
                    analysed: Analysed::default(),
                    buffers: &mut buffers,
                },
            };

            let mut words = Dictionaries::layer(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &FrozenDictionary::default(),
            );
            let whole = walking::whole_demand(relation);
            let (success, columns) = class_fill(&walk, &mut file, relation, &whole, &mut words);
            assert!(matches!(success, FactAnswer::Answered(_)));
            let keys = walking::declared_keys(relation);
            let [(_, place, _)] = keys.as_slice() else {
                panic!("expected one id column for {relation:?}")
            };
            let Some([id]) = columns.columns.get(*place).map(Vec::as_slice) else {
                panic!("expected exactly one constant expression for {relation:?}")
            };
            let keyed = key_demand(*place, u64::from(*id));
            let (key_success, key_columns) =
                class_fill(&walk, &mut file, relation, &keyed, &mut words);
            assert!(matches!(
                key_success,
                FactAnswer::Answered(FillExtent::Asked)
            ));
            assert_eq!(key_columns.columns, columns.columns);
            // Leave the populated slots intact so dropping a partial guard leaks a real row.
            if relation == Relation::ConstantKey {
                file.indexed.buffers.keys.state = KeyTableState::Partial;
            } else {
                assert_eq!(relation, Relation::ExpressionShape);
                file.indexed.buffers.shapes.state = KeyTableState::Partial;
            }
            for demand in [&whole, &keyed] {
                let (answer, emitted) = class_fill(&walk, &mut file, relation, demand, &mut words);
                assert_eq!(
                    answer,
                    FactAnswer::Partial(PartialRows {
                        origin: ryo_language::connection::types::PartialOrigin::Unspecified,
                        cause: reason.to_owned().into(),
                        missing: Missing::Any
                    })
                );
                assert!(
                    emitted.columns.iter().all(Vec::is_empty),
                    "{relation:?} exposed stale classes"
                );
            }
            crate::domain::model::factory::new(QuietKit)
                .clear_key_table(&mut file.indexed.buffers.keys);
            crate::domain::model::factory::new(QuietKit)
                .clear_key_table(&mut file.indexed.buffers.shapes);
            file.indexed.analysed = Analysed::default();
            for (demand, answer) in [(&whole, success), (&keyed, key_success)] {
                let (recovered, output) =
                    class_fill(&walk, &mut file, relation, demand, &mut words);
                assert_eq!(recovered, answer);
                assert_eq!(output.columns, columns.columns);
            }
        },
    );
    assert_eq!(visits, 1);
}

#[derive(Clone, Copy, Debug)]
enum Given {
    /// Keyed-fill equivalence against whole fill.
    KeyCheck(KeyCheck),
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_read_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::BindingRead)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("binding_shadow_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::BindingShadow)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("constant_key_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::ConstantKey)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("expression_shape_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::ExpressionShape)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("expression_type_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::ExpressionType)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("function_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::Function)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("inherits_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::Inherits)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("lookup_scope_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::LookupScope)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("raw_format_segment_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::RawFormatSegment)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("reference_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::Reference)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("resolves_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::Resolves)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("scope_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::Scope)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("token_link_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Relation(Relation::TokenLink)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("undeclared_key_falls_back_to_whole_fill"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(KeyCheck::Undeclared),
        expect: Expect::Value(String::new()),
    },
];
fn subject(asked: Input) -> Result<Value, Failure> {
    match asked {
        Given::KeyCheck(check) => check_keys(check),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
