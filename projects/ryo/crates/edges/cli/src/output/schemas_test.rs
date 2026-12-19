//! What the schemas of this output accept and refuse, one row of `CASES` for each input: how a
//! typed cell is printed, and how a `RunReport` is written to a stream that takes it, refuses it,
//! or refuses its flush.
use super::CellSchema;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::output::RowWriter;
use crate::output::render::types::{
    DestinationService, DestinationServicePort as _, Document, Held,
};
use crate::output::{CellDisplayServicePort, ReportWriterServicePort as _};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::author::types::FilePath;
use ryo_query::inbound::use_cases::query::types::{
    QueryCell as Cell, QueryDiagnostic as ReadFailure, QueryFlag as FlagState,
    QueryNode as CellNode, QueryNodeFile as NodeFile, QueryNumber as CellNumber, QueryRoundTally,
    QuerySlot as Slot, QueryTableRow as TabularRow, QueryValueText as CellSymbol, RunReport,
    UnreadFile as Unread,
};
use ryo_relations::cells::types::{Locatedness, NodeId};
use ryo_table::table::types::{ByteSpan, ColumnName as Heading, Offset, Position, RowCount};
use std::io::{ErrorKind, Write as _};

/// What the stream does with the answer.
#[derive(Clone, Copy, Debug)]
enum Reader {
    /// It takes it.
    Takes,
    /// It refuses every write, with this error.
    Refuses(ErrorKind),
    /// It takes the writes and refuses the flush, with this error.
    RefusesFlush(ErrorKind),
}

/// What a row offers the schemas.
#[derive(Clone, Debug)]
enum Offered {
    /// A cell, printed as text and as JSON.
    Cell(Slot),
    /// A report of two columns and one row, written with `document` framing and summary counts.
    Rows(Document, Reader, usize, usize),
}

/// What a row gives the schemas.
type Input = Offered;
/// Empty string when output matches expected, otherwise the unexpected actual string.
type Value = String;
/// Why the answer could not be written.
type Failure = ErrorKind;

/// A span value from `start` to `end`.
fn span_slot(start: u32, end: u32) -> Slot {
    Slot::Value(Cell::Span(ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }))
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_file_is_its_path_as_text_and_a_string_as_json"),
        word: Word::Succeeds,
        input: || {
            Offered::Cell(Slot::Value(Cell::File(FilePath::from(
                "src/a.rs".to_owned(),
            ))))
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_text_is_itself_and_a_json_string"),
        word: Word::Succeeds,
        input: || Offered::Cell(Slot::Value(Cell::Symbol(CellSymbol::from("a \"name\"")))),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_number_is_written_in_decimal_and_is_a_json_number"),
        word: Word::Succeeds,
        input: || Offered::Cell(Slot::Value(Cell::Number(CellNumber::from(-7_i64)))),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_flag_is_written_as_boolean_word_and_json_string"),
        word: Word::Succeeds,
        input: || Offered::Cell(Slot::Value(Cell::Flag(FlagState::Raised))),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_span_is_its_two_ends_and_a_json_object_of_them"),
        word: Word::Succeeds,
        input: || Offered::Cell(span_slot(3_u32, 14_u32)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_span_the_parser_gave_none_is_unlocated_and_json_null"),
        word: Word::Succeeds,
        input: || Offered::Cell(Slot::Value(Cell::Span(ByteSpan::NO_SPAN))),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_node_with_known_file_prints_path_and_position"),
        word: Word::Succeeds,
        input: || {
            Offered::Cell(Slot::Value(Cell::Node(CellNode {
                id: NodeId::from((1_u64 << 32_u32) | 3_u64),
                file: NodeFile::Known(FilePath::from("lib.rs".to_owned())),
            })))
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_node_without_file_prints_raw_identity"),
        word: Word::Succeeds,
        input: || {
            Offered::Cell(Slot::Value(Cell::Node(CellNode {
                id: NodeId::from(42_u64),
                file: NodeFile::Unknown,
            })))
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_cell_with_no_value_is_nothing_and_json_null"),
        word: Word::Succeeds,
        input: || Offered::Cell(Slot::Nothing),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("text_is_headings_then_a_line_a_row"),
        word: Word::Succeeds,
        input: || Offered::Rows(Document::Lines, Reader::Takes, 1_usize, 1_usize),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("json_is_one_document_of_typed_cells"),
        word: Word::Succeeds,
        input: || Offered::Rows(Document::Whole, Reader::Takes, 1_usize, 1_usize),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_cut_answer_says_how_many_rows_it_has_and_how_many_it_shows"),
        word: Word::Succeeds,
        input: || Offered::Rows(Document::Lines, Reader::Takes, 10_638_912_usize, 1_usize),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("json_carries_the_count_and_what_was_shown"),
        word: Word::Succeeds,
        input: || Offered::Rows(Document::Whole, Reader::Takes, 5_usize, 1_usize),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_reader_that_left_closes_the_answer"),
        word: Word::Refuses,
        input: || {
            Offered::Rows(
                Document::Lines,
                Reader::Refuses(ErrorKind::BrokenPipe),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(ErrorKind::BrokenPipe),
    },
    Case {
        name: CaseName("a_stream_that_fails_fails_the_answer"),
        word: Word::Fails,
        input: || {
            Offered::Rows(
                Document::Lines,
                Reader::Refuses(ErrorKind::StorageFull),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(ErrorKind::StorageFull),
    },
    Case {
        name: CaseName("a_reader_that_left_before_the_flush_closes_the_answer"),
        word: Word::Refuses,
        input: || {
            Offered::Rows(
                Document::Whole,
                Reader::RefusesFlush(ErrorKind::BrokenPipe),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(ErrorKind::BrokenPipe),
    },
    Case {
        name: CaseName("a_flush_that_fails_fails_the_answer"),
        word: Word::Fails,
        input: || {
            Offered::Rows(
                Document::Whole,
                Reader::RefusesFlush(ErrorKind::StorageFull),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(ErrorKind::StorageFull),
    },
];

/// What each succeeding row must write, by its input.
fn wanted(input: &Offered) -> &'static str {
    match input {
        Offered::Cell(Slot::Value(Cell::File(_))) => "src/a.rs\n\"src/a.rs\"",
        Offered::Cell(Slot::Value(Cell::Symbol(_))) => "a \"name\"\n\"a \\\"name\\\"\"",
        Offered::Cell(Slot::Value(Cell::Number(_))) => "-7\n-7",
        Offered::Cell(Slot::Value(Cell::Flag(_))) => "true\n\"true\"",
        Offered::Cell(Slot::Value(Cell::Span(span))) if *span == ByteSpan::NO_SPAN => {
            "unlocated\nnull"
        }
        Offered::Cell(Slot::Value(Cell::Span(_))) => "3..14\n{\"start\":3,\"end\":14}",
        Offered::Cell(Slot::Value(Cell::Node(node))) if matches!(node.file, NodeFile::Known(_)) => {
            "lib.rs#3\n\"lib.rs#3\""
        }
        Offered::Cell(Slot::Value(Cell::Node(_))) => "42\n\"42\"",
        Offered::Cell(Slot::Nothing) => "\nnull",
        Offered::Rows(Document::Whole, _, 5_usize, _) => {
            "{\"columns\":[\"a\",\"b\"],\"rows\":[[\"x\",{\"start\":0,\"end\":2},7,null]],\"count\":5,\"shown\":1,\"unread\":[\"f.rs: why\"]}\n"
        }
        Offered::Rows(Document::Whole, _, _, _) => {
            "{\"columns\":[\"a\",\"b\"],\"rows\":[[\"x\",{\"start\":0,\"end\":2},7,null]],\"count\":1,\"shown\":1,\"unread\":[\"f.rs: why\"]}\n"
        }
        Offered::Rows(Document::Lines, _, total, shown) if total > shown => {
            "a\tb\nx\t0..2\t7\t\n10,638,912 rows; showing 1. Use --limit <n> for more.\nunread f.rs: why\n"
        }
        Offered::Rows(Document::Lines, _, _, _) => "a\tb\nx\t0..2\t7\t\nunread f.rs: why\n",
    }
}

/// Prints a cell or writes a `RunReport` and compares against `wanted`.
fn subject(input: Input) -> Result<Value, Failure> {
    let expected = wanted(&input);
    let written = match input {
        Offered::Cell(slot) => {
            let cells = ryo_relations::cells::factory::new(Off);
            let cell = CellSchema {
                slot: &slot,
                cells: &cells,
            };
            let json = serde_json::to_string(&cell).expect("serialize a typed cell");
            format!("{cell}\n{json}")
        }
        Offered::Rows(document, reader, total, shown) => {
            let kept = Held::default();
            let report = RunReport {
                columns: vec![Heading::from("a".to_owned()), Heading::from("b".to_owned())],
                rows: vec![TabularRow {
                    cells: vec![
                        Slot::Value(Cell::Symbol(CellSymbol::from("x"))),
                        span_slot(0_u32, 2_u32),
                        Slot::Value(Cell::Number(CellNumber::from(7_i64))),
                        Slot::Nothing,
                    ],
                }],
                unread: vec![Unread {
                    path: FilePath::from("f.rs".to_owned()),
                    reason: ReadFailure::from("why".to_owned()),
                }],
                total: RowCount::from(total),
                shown: RowCount::from(shown),
                round_tally: QueryRoundTally::default(),
            };
            let writer = RowWriter::new(ryo_relations::cells::factory::new(Off), document, Off);
            let mut stream = match reader {
                Reader::Refuses(kind) => DestinationService::Refusing(kind).stream(),
                Reader::RefusesFlush(kind) => DestinationService::RefusingFlush(kind).stream(),
                Reader::Takes => DestinationService::Captured(kept.clone()).stream(),
            };
            for chunk in writer.stream_report(&report) {
                let text = chunk.map_err(|error| error.kind())?;
                stream
                    .write_all(text.as_bytes())
                    .map_err(|error| error.kind())?;
            }
            stream.flush().map_err(|error| error.kind())?;
            String::from_utf8_lossy(&kept.take()).into_owned()
        }
    };
    Ok(if written == expected {
        String::new()
    } else {
        written
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}

/// Give real slots a different, observable interpretation from the production codec.
struct RemappedCells;

impl CellDisplayServicePort for RemappedCells {
    fn node_position(&self, node: NodeId) -> Position {
        assert_eq!(node, NodeId::from(3_u64));
        Position::from(97_u32)
    }

    fn location(&self, span: ByteSpan) -> Locatedness {
        assert_eq!(Slot::Value(Cell::Span(span)), span_slot(2, 5));
        Locatedness::Absent
    }
}

#[test]
fn both_encoders_use_the_bound_cell_interpretation() {
    let report = RunReport {
        columns: vec![
            Heading::from("node".to_owned()),
            Heading::from("span".to_owned()),
        ],
        rows: vec![TabularRow {
            cells: vec![
                Slot::Value(Cell::Node(CellNode {
                    id: NodeId::from(3_u64),
                    file: NodeFile::Known(FilePath::from("lib.rs".to_owned())),
                })),
                span_slot(2, 5),
            ],
        }],
        unread: Vec::new(),
        total: RowCount::from(1_usize),
        shown: RowCount::from(1_usize),
        round_tally: QueryRoundTally::default(),
    };
    for (document, expected) in [
        (Document::Lines, "node\tspan\nlib.rs#97\tunlocated\n"),
        (
            Document::Whole,
            "{\"columns\":[\"node\",\"span\"],\"rows\":[[\"lib.rs#97\",null]],\"count\":1,\"shown\":1,\"unread\":[]}\n",
        ),
    ] {
        let kit = Recorder::default();
        let writer = RowWriter::new(RemappedCells, document, kit.clone());
        let held = Held::default();
        let mut stream = DestinationService::Captured(held.clone()).stream();
        for chunk in writer.stream_report(&report) {
            let text = chunk.expect("encode report");
            stream.write_all(text.as_bytes()).expect("write report");
        }
        stream.flush().expect("flush report");
        assert_eq!(held.take(), expected.as_bytes());
        let snapshot = kit.snapshot().expect("balanced measurements");
        assert_eq!(
            snapshot.threads[&std::thread::current().id()].points["cli.render.rows"].calls,
            1
        );
    }
}
