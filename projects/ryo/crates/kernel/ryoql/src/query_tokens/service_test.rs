//! Quoted, unquoted and partial column references preserve token boundaries.
use super::interface::QueryTokensServicePort;
use crate::program_line::interface::ProgramLineServicePort as _;
use crate::program_line::types::ProgramLine;
use crate::query_syntax::interface::QuerySyntaxServicePort as _;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::ColumnReference;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::query_tokens::types::WrittenLiteral;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::cells::types::Integer;
use winnow::ModalResult;
use winnow::Parser as _;
use winnow::error::ContextError;
use winnow::error::ErrMode;
use winnow::stream::LocatingSlice;

#[test]
fn qualified_names_keep_their_alias_and_borrowed_lexical_boundary() {
    let mut input = LocatingSlice::new(r#"left."column x";"#);
    let column = crate::query_tokens::factory::new(Off)
        .column_reference(&mut input)
        .expect("qualified column");
    assert_eq!(column.column.as_ref(), "column x");
    assert_eq!(input.as_ref(), &";");
    let mut invalid = LocatingSlice::new("token.?");
    let col = crate::query_tokens::factory::new(Off)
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
            crate::query_tokens::factory::new(Off)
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
    let kit = Recorder::default();
    let reader = crate::query_tokens::factory::new(kit.clone());
    let text = r#"keep(from=rows, by="kind",)"#;
    let call = reader
        .call(&mut LocatingSlice::new(text))
        .expect("call with trailing comma");
    let [source, key] = call.arguments.as_slice() else {
        panic!("expected two ordered arguments");
    };
    assert_eq!(source.name.as_ref(), "from");
    let ArgumentValue::Word(rows) = &source.value else {
        panic!("expected a bare input name");
    };
    assert_eq!(rows.as_ref(), "rows");
    assert_eq!(key.name.as_ref(), "by");
    let ArgumentValue::Text(kind) = &key.value else {
        panic!("expected a quoted key");
    };
    assert_eq!(kind.as_ref(), "kind");
    assert_eq!(call.span, crate::cases::span(0, text.len()));
    assert!(matches!(
        reader.call(&mut LocatingSlice::new("keep(from=)")),
        Err(ErrMode::Backtrack(_))
    ));
    let snapshot = kit.snapshot().expect("balanced call parsing");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_ryoql::query_tokens::service::call"].calls, 2);
}

/// Use markers for names, calls and the select and where keywords.
struct MarkerTokens<T>(T);
impl<'i, T: QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>>
    QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>> for MarkerTokens<T>
{
    fn word(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        '?'.void().parse_next(input)?;
        Ok(BareWord("replacement"))
    }
    fn call(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Call> {
        '~'.void().parse_next(input)?;
        self.0.call(&mut LocatingSlice::new("selected()"))
    }
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        let mut ordinary = self.0.keyword(expected);
        move |input| {
            if expected == Keyword::Select {
                "choose".map(BareWord).parse_next(input)
            } else if expected == Keyword::Where {
                "when".map(BareWord).parse_next(input)
            } else {
                ordinary(input)
            }
        }
    }
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.mark(expected)
    }
    fn operand(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenOperand> {
        self.0.operand(input)
    }
    fn function(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenApplied> {
        self.0.function(input)
    }
    fn column_reference(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ColumnReference> {
        self.0.column_reference(input)
    }
    fn number(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Integer> {
        self.0.number(input)
    }
    fn name_or_string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.name_or_string(input)
    }
    fn quoted(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        self.0.quoted(input)
    }
    fn string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenLiteral> {
        self.0.string(input)
    }
}

#[test]
fn statement_and_expression_readers_use_the_selected_tokens() {
    let reader = crate::program_line::factory::new(
        crate::query_syntax::factory::new(
            MarkerTokens(crate::query_tokens::factory::new(Off)),
            Off,
        ),
        MarkerTokens(crate::query_tokens::factory::new(Off)),
        Off,
    );
    let step = reader
        .line(&mut LocatingSlice::new("let ? = ~;"))
        .expect("selected token markers");
    let ProgramLine::Step(step) = step else {
        panic!("unexpected line")
    };
    assert_eq!(step.name.0.to_string(), "replacement");
    let Expression::Call(call) = step.expression else {
        panic!("expected selected call");
    };
    assert_eq!(call.name.as_ref(), "selected");
}

#[test]
fn select_and_filters_use_the_selected_keywords() {
    let reader = crate::query_syntax::factory::new(
        MarkerTokens(crate::query_tokens::factory::new(Off)),
        Off,
    );
    let mut input = LocatingSlice::new(r#"choose * from "function" when kind="node""#);
    let Expression::Select(select) = reader.expression(&mut input).expect("selected keywords")
    else {
        panic!("expected a select expression");
    };
    assert_eq!(select.filters.len(), 1);
    assert_eq!(*input, "");
}

fn check(
    service: &impl for<'i> QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>,
) {
    let mut source = LocatingSlice::new("rows() tail");
    let _parsed = service.call(&mut source).expect("accepted");
    assert_eq!(*source, " tail");
    assert!(matches!(
        service.call(&mut LocatingSlice::new("rows(")),
        Err(ErrMode::Backtrack(_))
    ));
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(Off));
}
