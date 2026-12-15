//! What the schemas of this output accept and refuse, one row of `CASES` for each input: how a
//! typed cell is printed, and how a `RunReport` is written to a stream that takes it, refuses it,
//! or refuses its flush.

use std::io::Write;
use std::sync::{Arc, Mutex};

use crate::output::render::interface::ReportWriter as _;
use ryo_language::FilePath;
use ryo_query::{
    Cell, CellNode, CellNumber, CellSymbol, FlagState, Heading, NodeFile, ReadFailure, RunReport,
    Slot, TabularRow, Unread,
};
use ryo_relations::{CellsService, cells::types::NodeId};
use ryo_table::table::types::{ByteSpan, Offset, RowCount};

use super::{CellSchema, RowWriter};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::output::render::types::Document;

/// A stream the test can read back.
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|poisoned| std::io::Error::other(poisoned.to_string()))?
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A stream that refuses everything, as a reader that left does or as a full disk does.
struct Refusing(std::io::ErrorKind);

impl Write for Refusing {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(self.0.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A stream that takes every write and refuses the flush.
struct RefusingFlush(std::io::ErrorKind);

impl Write for RefusingFlush {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(self.0.into())
    }
}

/// What the stream does with the answer.
#[derive(Clone, Copy, Debug)]
enum Reader {
    /// It takes it.
    Takes,
    /// It refuses every write, with this error.
    Refuses(std::io::ErrorKind),
    /// It takes the writes and refuses the flush, with this error.
    RefusesFlush(std::io::ErrorKind),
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
type Failure = std::io::ErrorKind;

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
        input: || {
            Offered::Cell(Slot::Value(Cell::Span(
                ryo_table::table::types::ByteSpan::NO_SPAN,
            )))
        },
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
                Reader::Refuses(std::io::ErrorKind::BrokenPipe),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(std::io::ErrorKind::BrokenPipe),
    },
    Case {
        name: CaseName("a_stream_that_fails_fails_the_answer"),
        word: Word::Fails,
        input: || {
            Offered::Rows(
                Document::Lines,
                Reader::Refuses(std::io::ErrorKind::StorageFull),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(std::io::ErrorKind::StorageFull),
    },
    Case {
        name: CaseName("a_reader_that_left_before_the_flush_closes_the_answer"),
        word: Word::Refuses,
        input: || {
            Offered::Rows(
                Document::Whole,
                Reader::RefusesFlush(std::io::ErrorKind::BrokenPipe),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(std::io::ErrorKind::BrokenPipe),
    },
    Case {
        name: CaseName("a_flush_that_fails_fails_the_answer"),
        word: Word::Fails,
        input: || {
            Offered::Rows(
                Document::Whole,
                Reader::RefusesFlush(std::io::ErrorKind::StorageFull),
                1_usize,
                1_usize,
            )
        },
        expect: Expect::Error(std::io::ErrorKind::StorageFull),
    },
];

/// What each succeeding row must write, by its input.
fn wanted(input: &Offered) -> &'static str {
    match input {
        Offered::Cell(Slot::Value(Cell::File(_))) => "src/a.rs\n\"src/a.rs\"",
        Offered::Cell(Slot::Value(Cell::Symbol(_))) => "a \"name\"\n\"a \\\"name\\\"\"",
        Offered::Cell(Slot::Value(Cell::Number(_))) => "-7\n-7",
        Offered::Cell(Slot::Value(Cell::Flag(_))) => "true\n\"true\"",
        Offered::Cell(Slot::Value(Cell::Span(span)))
            if *span == ryo_table::table::types::ByteSpan::NO_SPAN =>
        {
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
            let cell = CellSchema {
                slot: &slot,
                cells: &CellsService,
            };
            let json = serde_json::to_string(&cell).expect("serialize a typed cell");
            format!("{cell}\n{json}")
        }
        Offered::Rows(document, reader, total, shown) => {
            let kept = Arc::new(Mutex::new(Vec::new()));
            let mut report = RunReport::default();
            report.columns = vec![Heading::from("a"), Heading::from("b")];
            report.rows = vec![TabularRow {
                cells: vec![
                    Slot::Value(Cell::Symbol(CellSymbol::from("x"))),
                    span_slot(0_u32, 2_u32),
                    Slot::Value(Cell::Number(CellNumber::from(7_i64))),
                    Slot::Nothing,
                ],
            }];
            report.unread = vec![Unread {
                path: FilePath::from("f.rs".to_owned()),
                reason: ReadFailure::from("why".to_owned()),
            }];
            report.total = RowCount::from(total);
            report.shown = RowCount::from(shown);
            let writer = RowWriter::new(CellsService, document, instrumentation::Off);
            match reader {
                Reader::Refuses(kind) => writer.write_report(&report, Refusing(kind)),
                Reader::RefusesFlush(kind) => writer.write_report(&report, RefusingFlush(kind)),
                Reader::Takes => writer.write_report(&report, Shared(Arc::clone(&kept))),
            }
            .map_err(|error| error.kind())?;
            kept.lock()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default()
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
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}

/// Give real slots a different, observable interpretation from the production codec.
struct RemappedCells;

impl crate::output::render::interface::CellDisplay for RemappedCells {
    fn node_position(&self, node: NodeId) -> ryo_table::table::types::Position {
        assert_eq!(node, NodeId::from(3_u64));
        ryo_table::table::types::Position::from(97_u32)
    }

    fn location(&self, span: ByteSpan) -> ryo_relations::cells::types::Locatedness {
        assert_eq!(Slot::Value(Cell::Span(span)), span_slot(2, 5));
        ryo_relations::cells::types::Locatedness::Absent
    }
}

#[test]
fn both_encoders_use_the_bound_cell_interpretation() {
    let mut report = RunReport::default();
    report.columns = vec![Heading::from("node"), Heading::from("span")];
    report.rows = vec![TabularRow {
        cells: vec![
            Slot::Value(Cell::Node(CellNode {
                id: NodeId::from(3_u64),
                file: NodeFile::Known(FilePath::from("lib.rs".to_owned())),
            })),
            span_slot(2, 5),
        ],
    }];
    report.total = RowCount::from(1_usize);
    report.shown = RowCount::from(1_usize);
    for (document, expected) in [
        (Document::Lines, "node\tspan\nlib.rs#97\tunlocated\n"),
        (
            Document::Whole,
            "{\"columns\":[\"node\",\"span\"],\"rows\":[[\"lib.rs#97\",null]],\"count\":1,\"shown\":1,\"unread\":[]}\n",
        ),
    ] {
        let kit = instrumentation::recording::Recorder::default();
        let writer = RowWriter::new(RemappedCells, document, kit.clone());
        let mut bytes = Vec::new();
        writer
            .write_report(&report, &mut bytes)
            .expect("encode report");
        assert_eq!(bytes, expected.as_bytes());
        let snapshot = kit.snapshot().expect("balanced measurements");
        assert_eq!(
            snapshot.threads[&std::thread::current().id()].points["cli.render.rows"].calls,
            1
        );
    }
}
