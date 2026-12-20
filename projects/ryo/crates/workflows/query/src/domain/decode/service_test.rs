//! Unit tests for pure answer decoding and tabular `rows` projection.
use super::interface::{DecodeServicePort, DecodeTableServicePort as _};
use super::types::{
    CellNode, CellNumber, CellSymbol, DecodedCell, EmittedColumn, EmittedRow, NodeFile,
    QueryPlurality, RowKey, RowLimit, Slot,
};
use crate::domain::admit::types::FlagState;
use instrumentation::Off;
use ryo_engine::answers::factory as answers_factory;
use ryo_engine::answers::types::AnswerWords;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::NodeId;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, Offset, RowCount, RowNumber, ShapeColumn,
};
use ryo_tree::locate::types::{Line, LineColumn, Place};

/// Minimal in-memory `StoredRead` table for testing answer decoding directly.
struct MockAnswers {
    /// Column kinds including trailing line and column.
    kinds: Vec<CellKind>,
    /// Row raw cell values converted to [`CellWord`] on read.
    rows: Vec<Vec<u64>>,
}

impl StoredRead for MockAnswers {
    fn width(&self) -> Count {
        Count::from(self.kinds.len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.kinds.get(idx).copied().unwrap_or(CellKind::Number)
    }

    fn rows(&self) -> RowCount {
        RowCount::from(self.rows.len())
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.rows
            .get(row_idx)
            .and_then(|cells| cells.get(col_idx))
            .copied()
            .map_or_else(|| CellWord::from(u64::MAX), CellWord::from)
    }
}

/// Builds a valid rule identifier for tests.
fn rule_id(name: &str) -> RuleId {
    RuleId::try_from(WrittenText::from(name.to_owned())).expect("rule id must be valid")
}

/// Shared contract checker exercising stored answer decoding and row projection.
fn check<D>(decode: &D)
where
    D: DecodeServicePort,
{
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("num".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("flag".to_owned()),
            kind: CellKind::Flag,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let emit = PlanEmit {
        step: StepNumber::from(0_usize),
        subject: EmitSubject::from("num".to_owned()),
        key: vec![ColumnName::from("num".to_owned())],
        subject_column: ColumnNumber::from(0_u32),
    };
    let span_word = (0x0000_0000_0000_000a_u64 << 32_u32) | 0x0000_0000_0000_0019_u64;
    let table = MockAnswers {
        kinds: vec![
            CellKind::Number,
            CellKind::Flag,
            CellKind::Span,
            CellKind::Number,
            CellKind::Number,
        ],
        rows: vec![
            vec![(-7_i64).cast_unsigned(), 1_u64, span_word, 4_u64, 9_u64],
            vec![u64::MAX, 0_u64, u64::MAX, 0_u64, 0_u64],
        ],
    };

    let decoded = D::Table::from((decode, &table)).decode_answers(
        &rule_id("r1"),
        &emit,
        &shape,
        &AnswerWords::default(),
    );
    assert_eq!(decoded.len(), 2_usize, "two answer rows decoded");
    assert_eq!(
        decoded.first().map(|row| (&row.subject, row.place)),
        Some((
            &Slot::Value(DecodedCell::Number(CellNumber::from(-7_i64))),
            Place::At {
                line: Line::from(4_u32),
                column: LineColumn::from(9_u32),
            },
        )),
        "first row decodes number subject and coordinates"
    );
    assert_eq!(
        decoded
            .first()
            .and_then(|row| row.columns.get(1_usize))
            .map(|col| &col.value),
        Some(&Slot::Value(DecodedCell::Flag(FlagState::Raised))),
        "flag column decodes non-zero as Raised"
    );
    assert_eq!(
        decoded
            .first()
            .and_then(|row| row.columns.get(2_usize))
            .map(|col| &col.value),
        Some(&Slot::Value(DecodedCell::Span(ByteSpan {
            start: Offset::from(10_u32),
            end: Offset::from(25_u32),
        }))),
        "span column decodes high/low offsets"
    );
    assert_eq!(
        decoded.get(1_usize).map(|row| (&row.subject, row.place)),
        Some((
            &Slot::Value(DecodedCell::Number(CellNumber::from(-1_i64))),
            Place::Missing,
        )),
        "u64::MAX on CellKind::Number decodes as integer -1, and (0, 0) decodes to Place::Missing"
    );
    assert_eq!(
        decoded
            .get(1_usize)
            .and_then(|row| row.columns.get(2_usize))
            .map(|col| &col.value),
        Some(&Slot::Nothing),
        "u64::MAX on CellKind::Span decodes as Slot::Nothing"
    );
}

#[test]
fn decodes_stored_answers_with_trailing_coordinates_and_null_cells() {
    let decode = super::factory::new(answers_factory::new(Off), Off);
    check(&decode);
}

#[test]
fn decodes_negative_one_number_distinct_from_null_sentinels() {
    fn verify<D>(decode: &D)
    where
        D: DecodeServicePort,
    {
        let shape = Shape::from(vec![
            ShapeColumn {
                name: ColumnName::from("num".to_owned()),
                kind: CellKind::Number,
            },
            ShapeColumn {
                name: ColumnName::from("file".to_owned()),
                kind: CellKind::File,
            },
            ShapeColumn {
                name: ColumnName::from("sym".to_owned()),
                kind: CellKind::Symbol,
            },
            ShapeColumn {
                name: ColumnName::from("span".to_owned()),
                kind: CellKind::Span,
            },
        ]);
        let emit = PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("num".to_owned()),
            key: vec![ColumnName::from("num".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        };
        let table = MockAnswers {
            kinds: vec![
                CellKind::Number,
                CellKind::File,
                CellKind::Symbol,
                CellKind::Span,
                CellKind::Number,
                CellKind::Number,
            ],
            rows: vec![vec![
                (-1_i64).cast_unsigned(),
                u64::from(u32::MAX),
                u64::from(u32::MAX),
                u64::MAX,
                1_u64,
                1_u64,
            ]],
        };
        let decoded = D::Table::from((decode, &table)).decode_answers(
            &rule_id("r_neg"),
            &emit,
            &shape,
            &AnswerWords::default(),
        );
        let row = decoded.first().expect("one decoded row");
        assert_eq!(
            row.subject,
            Slot::Value(DecodedCell::Number(CellNumber::from(-1_i64))),
            "integer -1 must never decode as Slot::Nothing"
        );
        assert_eq!(
            row.columns.get(1_usize).map(|col| &col.value),
            Some(&Slot::Nothing),
            "NO_FILE sentinel decodes as Nothing"
        );
        assert_eq!(
            row.columns.get(2_usize).map(|col| &col.value),
            Some(&Slot::Nothing),
            "NO_SYMBOL sentinel decodes as Nothing"
        );
        assert_eq!(
            row.columns.get(3_usize).map(|col| &col.value),
            Some(&Slot::Nothing),
            "ryo_table::table::types::ByteSpan::NO_SPAN sentinel decodes as Nothing"
        );
    }

    let decode = super::factory::new(answers_factory::new(Off), Off);
    verify(&decode);
}

#[test]
fn projects_rows_with_heading_union_plurality_and_limit_truncation() {
    let decode = super::factory::new(answers_factory::new(Off), Off);
    let headings = vec![
        super::types::QueryColumnHeadings(vec![
            ColumnName::from("path".to_owned()),
            ColumnName::from("kind".to_owned()),
        ]),
        super::types::QueryColumnHeadings(vec![
            ColumnName::from("kind".to_owned()),
            ColumnName::from("name".to_owned()),
        ]),
    ];
    let emitted = vec![
        EmittedRow {
            rule: rule_id("1"),
            subject: Slot::Nothing,
            key: RowKey::default(),
            place: Place::At {
                line: Line::from(2_u32),
                column: LineColumn::from(5_u32),
            },
            columns: vec![
                EmittedColumn {
                    name: ColumnName::from("path".to_owned()),
                    value: Slot::Value(DecodedCell::Symbol(CellSymbol::from("a.txt"))),
                },
                EmittedColumn {
                    name: ColumnName::from("kind".to_owned()),
                    value: Slot::Value(DecodedCell::Symbol(CellSymbol::from("decl"))),
                },
            ],
        },
        EmittedRow {
            rule: rule_id("2"),
            subject: Slot::Nothing,
            key: RowKey::default(),
            place: Place::Missing,
            columns: vec![EmittedColumn {
                name: ColumnName::from("name".to_owned()),
                value: Slot::Value(DecodedCell::Symbol(CellSymbol::from("foo"))),
            }],
        },
    ];

    let table = decode.project_rows(
        &headings,
        &emitted,
        RowLimit::from(1_usize),
        QueryPlurality::Several,
    );
    assert_eq!(
        table.columns,
        vec![
            ColumnName::from("rule".to_owned()),
            ColumnName::from("path".to_owned()),
            ColumnName::from("kind".to_owned()),
            ColumnName::from("name".to_owned()),
            ColumnName::from("line".to_owned()),
            ColumnName::from("column".to_owned()),
        ],
        "several queries prefix rule, union headings once in order, and append line/column"
    );
    assert_eq!(
        table.total,
        RowCount::from(2_usize),
        "total counts all rows"
    );
    assert_eq!(table.shown, RowCount::from(1_usize), "shown respects limit");
    assert_eq!(
        table.rows.first().map(|row| &row.cells),
        Some(&vec![
            Slot::Value(DecodedCell::Symbol(CellSymbol::from("1"))),
            Slot::Value(DecodedCell::Symbol(CellSymbol::from("a.txt"))),
            Slot::Value(DecodedCell::Symbol(CellSymbol::from("decl"))),
            Slot::Nothing,
            Slot::Value(DecodedCell::Number(CellNumber::from(2_i64))),
            Slot::Value(DecodedCell::Number(CellNumber::from(5_i64))),
        ]),
        "missing name cell fills with Slot::Nothing"
    );

    let empty_one = decode.project_rows(
        &[super::types::QueryColumnHeadings(vec![ColumnName::from(
            "path".to_owned(),
        )])],
        &[],
        RowLimit::default(),
        QueryPlurality::One,
    );
    assert_eq!(
        empty_one.columns,
        vec![
            ColumnName::from("path".to_owned()),
            ColumnName::from("line".to_owned()),
            ColumnName::from("column".to_owned()),
        ],
        "single zero-row query retains headings without rule column"
    );
}

#[test]
fn decodes_node_cells_with_typed_node_id_and_unknown_file_state() {
    fn verify<D>(decode: &D)
    where
        D: DecodeServicePort,
    {
        let shape = Shape::from(vec![ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        }]);
        let emit = PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("node".to_owned()),
            key: vec![ColumnName::from("node".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        };
        let words = AnswerWords::default();
        let unknown_node = (0x0000_0000_0000_00ff_u64 << 32_u32) | 9_u64;
        let table = MockAnswers {
            kinds: vec![CellKind::Node, CellKind::Number, CellKind::Number],
            rows: vec![
                vec![unknown_node, 2_u64, 1_u64],
                vec![u64::MAX, 0_u64, 0_u64],
            ],
        };

        let decoded = D::Table::from((decode, &table)).decode_answers(
            &rule_id("r_node"),
            &emit,
            &shape,
            &words,
        );
        assert_eq!(decoded.len(), 2_usize);
        assert_eq!(
            decoded.first().map(|row| &row.subject),
            Some(&Slot::Value(DecodedCell::Node(CellNode {
                id: NodeId::from(unknown_node),
                file: NodeFile::Unknown,
            }))),
            "node cell preserves typed DecodedCell::Node with Unknown file state"
        );
        assert_eq!(
            decoded.get(1_usize).map(|row| &row.subject),
            Some(&Slot::Nothing),
            "NULL_CELL_WORD decodes as Slot::Nothing"
        );
    }

    let decode = super::factory::new(answers_factory::new(Off), Off);
    verify(&decode);
}
