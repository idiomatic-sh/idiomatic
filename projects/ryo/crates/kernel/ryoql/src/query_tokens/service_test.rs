//! Quoted, unquoted and partial column references preserve token boundaries.
use super::interface::QueryTokens as _;
use winnow::stream::LocatingSlice;

#[test]
fn qualified_names_keep_their_alias_and_borrowed_lexical_boundary() {
    let mut input = LocatingSlice::new(r#"left."column x";"#);
    let column = crate::QueryTokensService::new(Off)
        .column_reference(&mut input)
        .expect("qualified column");
    assert_eq!(column.column.as_ref(), "column x");
    assert_eq!(input.as_ref(), &";");
    let mut invalid = LocatingSlice::new("token.?");
    let col = crate::QueryTokensService::new(Off)
        .column_reference(&mut invalid)
        .expect("valid unqualified prefix");
    assert_eq!(col.column.as_ref(), "token");
    assert_eq!(invalid.as_ref(), &".?");
}

#[test]
fn words_stop_before_multibyte_or_punctuation_and_preserve_case() {
    for (input, expected) in [("A-9_é", "A-9_"), ("root.", "root"), ("_n:", "_n")] {
        let mut cursor = LocatingSlice::new(input);
        assert_eq!(
            crate::QueryTokensService::new(Off)
                .word(&mut cursor)
                .expect("word")
                .0,
            expected
        );
        assert_eq!(
            cursor.as_ref(),
            &input.get(expected.len()..).expect("ASCII boundary")
        );
    }
}

#[test]
fn call_reader_accepts_trailing_commas_and_rejects_incomplete_arguments() {
    let kit = instrumentation::recording::Recorder::default();
    let reader = crate::QueryTokensService::new(kit.clone());
    let text = r#"keep(from=rows, by="kind",)"#;
    let call = reader
        .call(&mut LocatingSlice::new(text))
        .expect("call with trailing comma");
    let [source, key] = call.arguments.as_slice() else {
        panic!("expected two ordered arguments");
    };
    assert_eq!(crate::program::service::spelling(&source.name), "from");
    let crate::ArgumentValue::Word(rows) = &source.value else {
        panic!("expected a bare input name");
    };
    assert_eq!(crate::program::service::spelling(rows), "rows");
    assert_eq!(crate::program::service::spelling(&key.name), "by");
    let crate::ArgumentValue::Text(kind) = &key.value else {
        panic!("expected a quoted key");
    };
    assert_eq!(crate::program::service::spelling(kind), "kind");
    assert_eq!(call.span, crate::cases::span(0, text.len()));
    assert!(matches!(
        reader.call(&mut LocatingSlice::new("keep(from=)")),
        Err(ErrMode::Backtrack(_))
    ));
    let snapshot = kit.snapshot().expect("balanced call parsing");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_ryoql::query_tokens::service::call"].calls, 2);
}

use super::types::BareWord;
use crate::syntax::constants::{Keyword, Mark};
use instrumentation::Off;
use winnow::{
    ModalResult, Parser as _,
    error::{ContextError, ErrMode},
};

/// Replace words and calls while keeping the ordinary keyword grammar.
struct MarkerTokens(crate::QueryTokensService<Off>);
impl<'i> super::interface::QueryTokens<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>
    for MarkerTokens
{
    fn word(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        '?'.void().parse_next(input)?;
        Ok(BareWord("replacement"))
    }
    fn call(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<crate::Call> {
        '~'.void().parse_next(input)?;
        self.0.call(&mut LocatingSlice::new("selected()"))
    }
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.keyword(expected)
    }
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.mark(expected)
    }
    fn operand(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<crate::WrittenOperand> {
        self.0.operand(input)
    }
    fn function(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<crate::WrittenApplied> {
        self.0.function(input)
    }
    fn column_reference(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<crate::ColumnReference> {
        self.0.column_reference(input)
    }
    fn number(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ryo_relations::Integer> {
        self.0.number(input)
    }
    fn name_or_string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.name_or_string(input)
    }
    fn quoted(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.quoted(input)
    }
    fn string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<crate::WrittenLiteral> {
        self.0.string(input)
    }
}

#[test]
fn statement_and_expression_readers_use_the_selected_tokens() {
    use crate::program_line::interface::DeclarationGrammar as _;
    let reader = crate::ProgramLineService::new(
        crate::QuerySyntaxService::new(MarkerTokens(crate::QueryTokensService::new(Off)), Off),
        MarkerTokens(crate::QueryTokensService::new(Off)),
        Off,
    );
    let step = reader
        .step_line(&mut LocatingSlice::new("let ? = ~;"))
        .expect("selected token markers");
    assert_eq!(step.name.0.to_string(), "replacement");
    let crate::Expression::Call(call) = step.expression else {
        panic!("expected selected call");
    };
    assert_eq!(crate::program::service::spelling(&call.name), "selected");
}
