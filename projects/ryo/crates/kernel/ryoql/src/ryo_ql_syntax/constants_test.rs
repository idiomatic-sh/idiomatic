//! Every original grammar production, keyword and punctuation mark has a working example.
use crate::program_line::interface::{DeclarationGrammar as _, ProgramLines as _};
use crate::program_text::interface::ProgramGrammar as _;
use crate::query_syntax::interface::{QueryExpressions as _, SelectGrammar as _};
use crate::query_tokens::interface::{CallArgumentGrammar as _, QueryTokens as _};
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use crate::ryo_ql_syntax::constants::{Keyword, Mark};
use crate::ryo_ql_syntax::service_test::GRAMMAR;
use crate::{ProgramLineService, QuerySyntaxService, QueryTokensService};
use instrumentation::Off;
use winnow::combinator;
use winnow::combinator::eof;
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
        parser: impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<O>,
        text: &'i str,
    ) -> usize {
        combinator::terminated(parser, eof)
            .parse(LocatingSlice::new(text))
            .map_or(1, |_| 0)
    }

    let documents = crate::cases::grammar(Off);
    let tokens = QueryTokensService::new(Off);
    let expressions = QuerySyntaxService::new(QueryTokensService::new(Off), Off);
    let lines = ProgramLineService::new(
        QuerySyntaxService::new(QueryTokensService::new(Off), Off),
        QueryTokensService::new(Off),
        Off,
    );
    match name {
        "program" => whole(|input| documents.program(input), text),
        "fragment_program" => whole(|input| documents.fragment_program(input), text),
        "fragment_line" => whole(|input| lines.fragment_line(input), text),
        "fragment_input_line" => whole(|cursor| lines.fragment_input_line(cursor), text),
        "fragment_output_line" => whole(|cursor| lines.fragment_output_line(cursor), text),
        "relation_signature" => whole(|cursor| lines.relation_signature(cursor), text),
        "fragment_return_line" => whole(|cursor| lines.fragment_return_line(cursor), text),
        "line" => whole(|input| lines.line(input), text),
        "import_line" => whole(|cursor| lines.import_line(cursor), text),
        "parameter_line" => whole(|cursor| lines.parameter_line(cursor), text),
        "step_line" => whole(|input| lines.step_line(input), text),
        "emit_line" => whole(|input| lines.emit_line(input), text),
        "observe_line" => whole(|cursor| lines.observe_line(cursor), text),
        "expression" => whole(|input| expressions.expression(input), text),
        "select" => whole(|cursor| expressions.select(cursor), text),
        "select_column" => whole(|cursor| expressions.select_column(cursor), text),
        "source" => whole(|cursor| expressions.source(cursor), text),
        "join" => whole(|cursor| expressions.join(cursor), text),
        "join_key" => whole(|cursor| expressions.join_key(cursor), text),
        "filters" => whole(|cursor| expressions.filters(cursor), text),
        "condition" => whole(|cursor| expressions.condition(cursor), text),
        "conjunction" => whole(|cursor| expressions.conjunction(cursor), text),
        "factor" => whole(|cursor| expressions.factor(cursor), text),
        "written_membership" => whole(|cursor| expressions.written_membership(cursor), text),
        "filter" => whole(|cursor| expressions.filter(cursor), text),
        "float_text_filter" => whole(|cursor| expressions.float_text_filter(cursor), text),
        "numeric_filter" => whole(|cursor| expressions.numeric_filter(cursor), text),
        "integer_successor_filter" => {
            whole(|cursor| expressions.integer_successor_filter(cursor), text)
        }
        "glob_filter" => whole(|cursor| expressions.glob_filter(cursor), text),
        "affix_filter" => whole(|cursor| expressions.affix_filter(cursor), text),
        "comparison_filter" => whole(|cursor| expressions.comparison_filter(cursor), text),
        "test" => whole(|cursor| expressions.test(cursor), text),
        "operand" => whole(|cursor| tokens.operand(cursor), text),
        "function" => whole(|cursor| tokens.function(cursor), text),
        "column_reference" => whole(|cursor| tokens.column_reference(cursor), text),
        "call" => whole(|input| tokens.call(input), text),
        "argument" => whole(|cursor| tokens.argument(cursor), text),
        "value" => whole(|cursor| tokens.value(cursor), text),
        "parameter" => whole(|cursor| tokens.parameter(cursor), text),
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
