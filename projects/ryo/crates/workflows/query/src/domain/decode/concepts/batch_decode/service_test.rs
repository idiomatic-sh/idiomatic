//! Unit tests for pure batched decoding of per-file outcomes and cross-file answers.
use super::interface::{BatchDecodeServicePort, SlotDecodeServicePort as _};
use super::types::{DecodeRefusal, FileOutcomes};
use crate::cases_test::tables::TestTable;
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::decode::factory as decode_factory;
use crate::domain::decode::types::{CellNode, DecodedCell, NodeFile, SkipReason, Slot};
use instrumentation::Off;
use ryo_engine::answers::factory as answers_factory;
use ryo_engine::answers::interface::AnswersServicePort as _;
use ryo_engine::answers::types::{AnswerWords, AnswerWordsIndex};
use ryo_engine::cross_file::types::CrossFileAnswer;
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan::types::{BindingPlace, RequestPlace, RuleAnswer, RuleOutcome};
use ryo_language::author::types::{FilePath, SourcePath, ToolMessage};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{RuleOrdinal, StepScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramParts, Programs, RuleCoverage,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::NodeId;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use std::collections::{BTreeMap, HashMap};

/// Minimal in-memory `StoredReadServicePort` table for batch decode unit tests.
struct StubTable;

impl StoredReadServicePort for StubTable {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }

    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }

    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }

    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}

/// Builds a minimal admitted `Programs` table for one rule.
fn sample_programs(kind: CellKind) -> Programs {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("path".to_owned()),
        kind,
    }]);
    let planned = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("path".to_owned()),
            key: vec![ColumnName::from("path".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::PerFile],
    };
    let plan = Plan {
        indices: HashMap::from([(RuleOrdinal::from(0_u32), Count::from(0_usize))]),
        relations: vec![PlanRelation {
            name: RelationName::from("filesystem.file".to_owned()),
            source: RelationSource::Catalog(Relation::FilesystemFile),
            shape,
        }],
        rules: vec![planned],
        unplanned: Vec::new(),
    };
    let dict_svc = crate::cases_test::catalog::dictionaries(Off);
    let mut dict = dict_svc.layer(&FrozenDictionary::default());
    let absent = dict_svc.reserve(&mut dict, TextBytes::from(&[][..]));
    let lower = crate::cases_test::plan::lower(Off);
    let prepare =
        crate::cases_test::plan::prepare(crate::cases_test::catalog::dictionaries(Off), Off);
    let worker = [WorkerRule {
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }];
    let graph = lower.logical(&plan, &worker);
    let inputs = LogicalInputs::from(&graph);
    let logical = lower.program(&inputs);
    let prepared = prepare
        .prepare(&logical, &[], &mut dict)
        .expect("prepare batch_decode rule");
    let frozen = dict_svc.freeze(dict);
    let entry = LoadEntry {
        rule: RuleOrdinal::from(0_u32),
        result: Ok(AdmittedRule {
            plan: prepared,
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: vec![(
                BindingSlice::Ordinary,
                RuleCoverage {
                    emit: StepScope::PerFile,
                    frontiers: Box::new([]),
                    reads: Box::new([]),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    };
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: vec![entry],
    })
}

/// Builds a minimal admitted rule spec matching `sample_programs`.
fn sample_spec() -> AdmittedRuleSpec {
    AdmittedRuleSpec {
        id: RuleId::try_from(WrittenText::from("r0".to_owned())).expect("valid rule id"),
        query: RyoQlQuery::try_from(QueryView::from(
            "let x = select path from \"filesystem.file\"; emit x subject \"path\" key(\"path\");",
        ))
        .expect("valid query"),
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        observations: Vec::new(),
        include_patterns: Vec::new(),
        exclude_patterns: Vec::new(),
    }
}

/// Shared contract checker exercising per-file syntax skip, cross-file extras, and refusals.
fn check<B>(batch: &B)
where
    B: BatchDecodeServicePort,
{
    let programs = sample_programs(CellKind::File);
    let specs = [sample_spec()];
    let paths = [FilePath::from("src/a.txt".to_owned())];
    let file_outcomes = [FileOutcomes::<StubTable> {
        file_index: Count::from(0_usize),
        outcomes: vec![RuleOutcome {
            binding: BindingPlace(Count::from(0_usize)),
            answer: RuleAnswer::SyntaxRejected,
        }],
    }];
    let closed_answers = [CrossFileAnswer::<StubTable> {
        request: RequestPlace::from(0_u32),
        rule: RuleOrdinal::from(0_u32),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
        skipped: Box::new([FilePath::from("src/b.txt".to_owned())]),
        partial: Box::new([]),
    }];

    let decoded = B::Session::from((batch, &file_outcomes[..], &closed_answers[..]))
        .decode_slot_answers(&paths, &specs, &programs)
        .expect("non-refused answers must decode");
    assert_eq!(decoded.rows, Vec::new());
    assert_eq!(decoded.skipped.len(), 2_usize);
    assert_eq!(
        decoded.skipped[0].path,
        FilePath::from("src/a.txt".to_owned())
    );
    assert_eq!(decoded.skipped[0].reason, SkipReason::SyntaxError);
    assert_eq!(
        decoded.skipped[1].path,
        FilePath::from("src/b.txt".to_owned())
    );

    let refused_outcomes = [FileOutcomes::<StubTable> {
        file_index: Count::from(0_usize),
        outcomes: vec![RuleOutcome {
            binding: BindingPlace(Count::from(0_usize)),
            answer: RuleAnswer::Refused(FileRefusal::Answer(ToolMessage::from("boom".to_owned()))),
        }],
    }];
    let refusal = B::Session::from((batch, &refused_outcomes[..], &[][..]))
        .decode_slot_answers(&paths, &specs, &programs)
        .expect_err("refused answer must surface DecodeRefusal");
    assert!(
        matches!(&refusal, DecodeRefusal(msg) if msg.contains("boom")),
        "refusal message must preserve engine wording"
    );
}

#[test]
fn decodes_slot_outcomes_and_propagates_refusals() {
    let decode = decode_factory::new(answers_factory::new(Off), Off);
    let batch = super::factory::new(decode, Off);
    check(&batch);
}

#[test]
fn node_ids_in_subject_keys_and_columns_use_slot_order_and_preserve_positions() {
    let answers = answers_factory::new(Off);
    let mut words = AnswerWordsIndex::default();
    let paths = [
        FilePath::from("z.ext".to_owned()),
        FilePath::from("a.ext".to_owned()),
    ];
    for path in paths.iter().rev() {
        let _ordinal = answers
            .intern_path(&mut words, SourcePath::from(path.as_ref()))
            .expect("worker path");
    }
    let rows = TestTable::from_rows(
        vec![CellKind::Node],
        vec![
            (vec![CellWord::from(17_u64)], 1_u32, 1_u32),
            (
                vec![CellWord::from(0x0000_0001_ffff_fffe_u64)],
                1_u32,
                1_u32,
            ),
            (
                vec![CellWord::from(0x0000_0002_0000_002a_u64)],
                1_u32,
                1_u32,
            ),
        ],
    );
    let outcome = FileOutcomes {
        file_index: Count::from(0_usize),
        outcomes: vec![RuleOutcome {
            binding: BindingPlace(Count::from(0_usize)),
            answer: RuleAnswer::Rows {
                rows,
                words: AnswerWords::from(&words),
                partial: Vec::new(),
            },
        }],
    };
    let batch = super::factory::new(decode_factory::new(answers, Off), Off);
    check_node_ids(&batch, &paths, &[outcome]);
}

fn check_node_ids<B>(batch: &B, paths: &[FilePath], outcomes: &[FileOutcomes<TestTable>])
where
    B: BatchDecodeServicePort,
{
    let decoded = B::Session::from((batch, outcomes, &[][..]))
        .decode_slot_answers(paths, &[sample_spec()], &sample_programs(CellKind::Node))
        .expect("decode packed nodes");
    let expected = [
        (NodeFile::Known(paths[1].clone()), 0x0000_0001_0000_0011_u64),
        (NodeFile::Known(paths[0].clone()), 0xffff_fffe_u64),
        (NodeFile::Unknown, 0x0000_0002_0000_002a_u64),
    ];
    assert_eq!(decoded.rows.len(), expected.len());
    for (row, (file, raw)) in decoded.rows.iter().zip(expected) {
        let node = Slot::Value(DecodedCell::Node(CellNode {
            file,
            id: NodeId::from(raw),
        }));
        assert_eq!(row.subject, node);
        assert_eq!(row.columns[0].value, node);
        assert_eq!(row.key.0, [node]);
    }
}
