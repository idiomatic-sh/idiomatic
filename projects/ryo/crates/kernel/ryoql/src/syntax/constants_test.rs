//! Every original grammar production, keyword and punctuation mark has a working example.
use crate::syntax::constants::{Keyword, Mark, keyword_text, mark_text};
use crate::syntax::service_test::GRAMMAR;
#[test]
fn every_production_example_is_read_whole_by_its_parser() {
    assert_eq!(uncovered(Coverage::ExamplesRead), 0);
}
#[test]
fn every_keyword_and_mark_is_written_in_a_form() {
    assert_eq!(uncovered(Coverage::WordsWritten), 0);
}
/// Every keyword, in the order the grammar meets them.
const KEYWORDS: [Keyword; 35] = [
    Keyword::Param,
    Keyword::Import,
    Keyword::Input,
    Keyword::Output,
    Keyword::Return,
    Keyword::Relation,
    Keyword::Let,
    Keyword::Emit,
    Keyword::Observe,
    Keyword::Subject,
    Keyword::Key,
    Keyword::Select,
    Keyword::From,
    Keyword::As,
    Keyword::Join,
    Keyword::On,
    Keyword::Where,
    Keyword::And,
    Keyword::Or,
    Keyword::Not,
    Keyword::In,
    Keyword::GlobAny,
    Keyword::FloatTextGte,
    Keyword::NumericGte,
    Keyword::NaturalLt,
    Keyword::IntegerSuccessor,
    Keyword::StartsWith,
    Keyword::Matches,
    Keyword::EndsWith,
    Keyword::Concat,
    Keyword::Pascal,
    Keyword::Camel,
    Keyword::Snake,
    Keyword::Kebab,
    Keyword::Lower,
];

/// Every mark.
const MARKS: [Mark; 3] = [Mark::Different, Mark::AtMost, Mark::AtLeast];

/// What a row of the grammar cases checks of the grammar table.
#[derive(Clone, Copy)]
enum Coverage {
    /// Each production's example read whole by its own parser fn.
    ExamplesRead,
    /// Each keyword and mark written in some production's form.
    WordsWritten,
}

/// Whether the parser fn `name` reads `text` to its end: 0 when it does, 1 when it does not or no parser fn has the name.
fn misread(name: &str, text: &str) -> usize {
    use winnow::combinator::{eof, terminated};
    use winnow::prelude::*;
    use winnow::stream::LocatingSlice;
    fn whole<'i, O>(
        parser: impl Parser<
            LocatingSlice<&'i str>,
            O,
            winnow::error::ErrMode<winnow::error::ContextError>,
        >,
        text: &'i str,
    ) -> usize {
        terminated(parser, eof)
            .parse(LocatingSlice::new(text))
            .map_or(1, |_| 0)
    }
    let lines = crate::program_line::service::LineReader::new(&instrumentation::Off);
    let documents = crate::program_text::service::ProgramReader::new(&instrumentation::Off);
    let expressions = crate::query_syntax::service::ExpressionReader::new(&instrumentation::Off);
    match name {
        "program" => whole(
            |input: &mut LocatingSlice<&str>| documents.program(input),
            text,
        ),
        "fragment_program" => whole(
            |input: &mut LocatingSlice<&str>| documents.fragment_program(input),
            text,
        ),
        "fragment_line" => whole(
            |input: &mut LocatingSlice<&str>| lines.fragment_line(input),
            text,
        ),
        "fragment_input_line" => whole(crate::program_line::service::fragment_input_line, text),
        "fragment_output_line" => whole(crate::program_line::service::fragment_output_line, text),
        "relation_signature" => whole(crate::program_line::service::relation_signature, text),
        "fragment_return_line" => whole(crate::program_line::service::fragment_return_line, text),
        "line" => whole(|input: &mut LocatingSlice<&str>| lines.line(input), text),
        "import_line" => whole(crate::program_line::service::import_line, text),
        "parameter_line" => whole(crate::program_line::service::parameter_line, text),
        "step_line" => whole(
            |input: &mut LocatingSlice<&str>| lines.step_line(input),
            text,
        ),
        "emit_line" => whole(
            |input: &mut LocatingSlice<&str>| lines.emit_line(input),
            text,
        ),
        "observe_line" => whole(crate::program_line::service::observe_line, text),
        "expression" => whole(
            |input: &mut LocatingSlice<&str>| expressions.expression(input),
            text,
        ),
        "select" => whole(crate::query_syntax::service::select, text),
        "select_column" => whole(crate::query_syntax::service::select_column, text),
        "source" => whole(crate::query_syntax::service::source, text),
        "join" => whole(crate::query_syntax::service::join, text),
        "join_key" => whole(crate::query_syntax::service::join_key, text),
        "filters" => whole(crate::query_syntax::service::filters, text),
        "condition" => whole(crate::query_syntax::service::condition, text),
        "conjunction" => whole(crate::query_syntax::service::conjunction, text),
        "factor" => whole(crate::query_syntax::service::factor, text),
        "written_membership" => whole(crate::query_syntax::service::written_membership, text),
        "filter" => whole(crate::query_syntax::service::filter, text),
        "float_text_filter" => whole(crate::query_syntax::service::float_text_filter, text),
        "numeric_filter" => whole(crate::query_syntax::service::numeric_filter, text),
        "integer_successor_filter" => {
            whole(crate::query_syntax::service::integer_successor_filter, text)
        }
        "glob_filter" => whole(crate::query_syntax::service::glob_filter, text),
        "affix_filter" => whole(crate::query_syntax::service::affix_filter, text),
        "comparison_filter" => whole(crate::query_syntax::service::comparison_filter, text),
        "test" => whole(crate::query_syntax::service::test, text),
        "operand" => whole(crate::query_tokens::service::operand, text),
        "function" => whole(crate::query_tokens::service::function, text),
        "column_reference" => whole(crate::query_tokens::service::column_reference, text),
        "call" => whole(
            |input: &mut LocatingSlice<&str>| {
                crate::query_tokens::service::CallReader::new(&instrumentation::Off).call(input)
            },
            text,
        ),
        "argument" => whole(crate::query_tokens::service::argument, text),
        "value" => whole(crate::query_tokens::service::value, text),
        "parameter" => whole(crate::query_tokens::service::parameter, text),
        "number" => whole(crate::query_tokens::service::number, text),
        "name_or_string" => whole(crate::query_tokens::service::name_or_string, text),
        "quoted" => whole(crate::query_tokens::service::quoted, text),
        "string" => whole(crate::query_tokens::service::string, text),
        "word" => whole(crate::query_tokens::service::word, text),
        _ => 1,
    }
}

/// How many entries break the row's check: 0 when the grammar table is whole.
fn uncovered(coverage: Coverage) -> usize {
    match coverage {
        Coverage::ExamplesRead => GRAMMAR
            .iter()
            .map(|line| misread(line.name, line.example))
            .sum(),
        Coverage::WordsWritten => {
            let written: Vec<&str> = GRAMMAR
                .iter()
                .flat_map(|line| line.form.split_whitespace())
                .map(|token| token.trim_matches(|character| character == '"' || character == ','))
                .collect();
            let missing = KEYWORDS
                .iter()
                .map(|keyword| keyword_text(*keyword))
                .chain(MARKS.iter().map(|mark| mark_text(*mark)))
                .filter(|text| !written.contains(text))
                .count();
            // `keyword_text` and `mark_text` match every variant with no wildcard, so their arms count the variants.
            let constants = include_str!("constants.rs");
            let arms = |prefix: &str| {
                constants
                    .lines()
                    .filter(|line| line.trim_start().starts_with(prefix) && line.contains(" => "))
                    .count()
            };
            let unlisted =
                arms("Keyword::").abs_diff(KEYWORDS.len()) + arms("Mark::").abs_diff(MARKS.len());
            missing + unlisted
        }
    }
}
