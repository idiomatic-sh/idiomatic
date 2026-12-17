//! Every original grammar production, keyword and punctuation mark has a working example.
use crate::program_line::interface::ProgramLineServicePort as _;
use crate::program_text::interface::ProgramTextServicePort as _;
use crate::query_syntax::interface::QuerySyntaxServicePort as _;
use crate::query_tokens::interface::QueryTokensServicePort as _;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use crate::ryo_ql_syntax::service_test::GRAMMAR;
use instrumentation::Off;
use winnow::combinator;
use winnow::combinator::eof;
use winnow::error::ErrMode;
use winnow::prelude::*;
use winnow::stream::LocatingSlice;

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
    fn whole<'i, O>(
        parser: impl FnMut(&mut QueryCursor<'i>) -> Result<O, GrammarFault>,
        text: &'i str,
    ) -> usize {
        combinator::terminated(delegate(parser), eof)
            .parse(LocatingSlice::new(text))
            .map_or(1, |_| 0)
    }

    let documents = crate::cases_test::grammar(Off);
    let tokens = crate::query_tokens::factory::new(Off);
    let expressions =
        crate::query_syntax::factory::new(crate::query_tokens::factory::new(Off), Off);
    let lines = crate::program_line::factory::new(
        crate::query_syntax::factory::new(crate::query_tokens::factory::new(Off), Off),
        crate::query_tokens::factory::new(Off),
        Off,
    );
    let expression = |source: &str| whole(|cursor| expressions.expression(cursor), source);
    let call = |source: &str| whole(|cursor| tokens.call(cursor), source);
    match name {
        "program" => documents.read_program(text.into()).map_or(1, |_| 0),
        "fragment_program" => documents.read_module(text.into()).map_or(1, |_| 0),
        "parse_fragment_line"
        | "fragment_input_line"
        | "fragment_output_line"
        | "fragment_return_line" => whole(|cursor| lines.fragment_line(cursor), text),
        "relation_signature" => whole(
            |cursor| lines.fragment_line(cursor),
            &format!("output {text};"),
        ),
        "parse_line" | "import_line" | "parameter_line" | "step_line" | "emit_line"
        | "observe_line" => whole(|cursor| lines.line(cursor), text),
        "parse_expression" | "select" => expression(text),
        "select_column" => expression(&format!("select {text} from l")),
        "source" => expression(&format!("select * from {text}")),
        "join" | "filters" => expression(&format!("select * from l{text}")),
        "join_key" => expression(&format!("select * from l join r on {text}")),
        "condition"
        | "conjunction"
        | "factor"
        | "written_membership"
        | "filter"
        | "float_text_filter"
        | "numeric_filter"
        | "integer_successor_filter"
        | "glob_filter"
        | "affix_filter"
        | "comparison_filter" => expression(&format!("select * from l where {text}")),
        "test" => expression(&format!("select * from l where kind {text} [1]")),
        "argument" => call(&format!("project({text})")),
        "value" | "parameter" => call(&format!("project(from={text})")),
        "operand" => whole(|cursor| tokens.operand(cursor), text),
        "function" => whole(|cursor| tokens.function(cursor), text),
        "column_reference" => whole(|cursor| tokens.column_reference(cursor), text),
        "parse_call" => whole(|input| tokens.call(input), text),
        "number" => whole(|cursor| tokens.number(cursor), text),
        "name_or_string" => whole(|cursor| tokens.name_or_string(cursor), text),
        "quoted" => whole(|cursor| tokens.quoted(cursor), text),
        "string" => whole(|cursor| tokens.string(cursor), text),
        "word" => whole(|cursor| tokens.word(cursor), text),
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
                .map(|keyword| ryo_ql_syntax_constants::keyword_text(*keyword))
                .chain(
                    MARKS
                        .iter()
                        .map(|mark| ryo_ql_syntax_constants::mark_text(*mark)),
                )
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

pub(crate) fn read<'i, T>(
    cursor: &mut QueryCursor<'i>,
    mut production: impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<T>,
) -> Result<T, GrammarFault> {
    let mut input = ryo_ql_syntax_constants::stream(*cursor)?;
    let result = production(&mut input);
    ryo_ql_syntax_constants::finish(cursor, input, result)
}
fn delegate<'i, T>(
    mut operation: impl FnMut(&mut QueryCursor<'i>) -> Result<T, GrammarFault>,
) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<T> {
    move |input| {
        let mut cursor = QueryCursor::from(*input);
        let result = operation(&mut cursor);
        ryo_ql_syntax_constants::advance(input, cursor, result)
    }
}

#[test]
fn reader_cannot_consume_by_substituting_an_unrelated_suffix() {
    for replacement in ["xxx", "longer than the whole source", "øabc", "abcd"] {
        let mut source = LocatingSlice::new("øabcd");
        let answer =
            ryo_ql_syntax_constants::advance(&mut source, QueryCursor::from(replacement), Ok(()));
        assert!(matches!(answer, Err(ErrMode::Cut(_))));
        assert_eq!(*source, "øabcd");
    }
    let mut source = LocatingSlice::new("øabcd");
    let cursor = QueryCursor::try_from((QueryCursor::from(source), "ø".len().into()))
        .expect("complete UTF-8 character");
    ryo_ql_syntax_constants::advance(&mut source, cursor, Ok(())).expect("actual suffix");
    assert_eq!(*source, "abcd");
}
