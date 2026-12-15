//! Keyed-fill equivalence checks against whole fills.

use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::ColumnSink;
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{declared_keys, walk_words, walked_with, whole_demand};
use crate::outbound::syntax::fixtures::library::fixture_sources;
use ryo_language::{
    CellWord, ColumnNumber, Demand, Dictionary, FactAnswer, FactSource as _, FillExtent, Relation,
    WalkError,
};

/// Mode of a keyed-fill equivalence check.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum KeyCheck {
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

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for KeyChecker<'_, W>
{
    fn visit<'file>(&mut self, file: ryo_language::ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        match self.asked {
            KeyCheck::Relation(relation) => {
                let mut whole = ColumnSink::default();
                let demand = whole_demand(relation);
                let answer = facts.fill(relation, &demand, self.words, &mut whole);
                if matches!(answer, FactAnswer::Refused(_)) {
                    return;
                }
                let expected = rows_of(&whole);
                for (column, place, _) in declared_keys(relation) {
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
                        let _unused = facts.fill(relation, &kd, self.words, &mut by_key);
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
                let demand = whole_demand(Relation::TokenLink);
                let _unused = facts.fill(Relation::TokenLink, &demand, self.words, &mut whole);
                let key = whole
                    .columns
                    .get(2_usize)
                    .and_then(|col| col.first().copied())
                    .map_or(0_u64, u64::from);
                let mut by_key = ColumnSink::default();
                let kd = key_demand(2_usize, key);
                let told = facts.fill(Relation::TokenLink, &kd, self.words, &mut by_key);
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
pub(in super::super) fn check_keys(asked: KeyCheck) -> Result<String, WalkError> {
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
    let walk = python_walk();
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
        PythonWalkScratch::default(),
    );
    let mut words = match walk_words(&walk) {
        Ok(words) => words,
        Err(_error) => return Err(WalkError::Library),
    };
    let mut faults = Vec::new();
    for (path, bytes) in fixture_sources()
        .map_err(|_unread| WalkError::Library)?
        .into_iter()
        .take(60_usize)
    {
        ryo_language::Dictionaries::clear(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut words,
        );
        let mut checker = KeyChecker {
            worker: &walk,
            path: &path,
            asked,
            words: &mut words,
            faults: &mut faults,
        };
        walked_with(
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

use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers};
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::PythonFile;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::DirectFile;
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{FileId, FrozenDictionary, Missing, NameText, PartialRows, SyntaxCompleteness};

/// Dispatch through the real worker and keep every emitted column, including partial fills.
fn class_fill<U, Voc>(
    reader: &crate::types::PythonWalk<
        QuietKit,
        impl crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort<QuietKit>,
        U,
        Voc,
        impl ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
        impl crate::domain::rendering::interface::RenderingServicePort<Instruments = QuietKit>
        + Send
        + Sync
        + 'static,
    >,
    file: &mut DirectFile<'_, QuietKit>,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
) -> (FactAnswer, ColumnSink)
where
    U: crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
{
    let mut sink = ColumnSink::default();
    let answer = ryo_language::connection::factory::new(reader, file)
        .fill(relation, demand, words, &mut sink);
    (answer, sink)
}

/// Even when populated slots remain in a refused table, neither fill may expose them.
/// The next file pass must again produce exactly the complete row in both demand modes.
fn check_class_refusal(relation: Relation, reason: &str) {
    let source = "1\n";
    let walk = crate::fixtures::contracts::walk_with_nodes(crate::domain::node::factory::new());
    let mut buffers = FillBuffers::default();
    let mut visits = 0_usize;
    viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        source,
        FileId::from(0_u32),
        &mut |view| {
            visits = visits.saturating_add(1);
            let target = view.model.target;
            let mut file = DirectFile {
                indexed: PythonFile {
                    builder: &walk.ports.builder,
                    types: &walk.ports.types,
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

            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let whole = whole_demand(relation);
            let (success, columns) =
                class_fill(&walk.ports.direct, &mut file, relation, &whole, &mut words);
            assert!(matches!(success, FactAnswer::Answered(_)));
            let keys = declared_keys(relation);
            let [(_, place, _)] = keys.as_slice() else {
                panic!("expected one id column for {relation:?}")
            };
            let Some([id]) = columns.columns.get(*place).map(Vec::as_slice) else {
                panic!("expected exactly one constant expression for {relation:?}")
            };
            let keyed = key_demand(*place, u64::from(*id));
            let (key_success, key_columns) =
                class_fill(&walk.ports.direct, &mut file, relation, &keyed, &mut words);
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
                let (answer, emitted) =
                    class_fill(&walk.ports.direct, &mut file, relation, demand, &mut words);
                assert_eq!(
                    answer,
                    FactAnswer::Partial(PartialRows {
                        cause: reason.to_owned().into(),
                        missing: Missing::Any
                    })
                );
                assert!(
                    emitted.columns.iter().all(Vec::is_empty),
                    "{relation:?} exposed stale classes"
                );
            }
            ModelService.clear_key_table(&mut file.indexed.buffers.keys);
            ModelService.clear_key_table(&mut file.indexed.buffers.shapes);
            file.indexed.analysed = Analysed::default();
            for (demand, answer) in [(&whole, success), (&keyed, key_success)] {
                let (recovered, output) =
                    class_fill(&walk.ports.direct, &mut file, relation, demand, &mut words);
                assert_eq!(recovered, answer);
                assert_eq!(output.columns, columns.columns);
            }
        },
    );
    assert_eq!(visits, 1);
}
