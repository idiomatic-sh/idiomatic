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
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::GrammarFault;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::query_tokens::types::WrittenLiteral;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::cells::types::Integer;
use winnow::Parser as _;

#[test]
fn qualified_names_keep_their_alias_and_borrowed_lexical_boundary() {
    let mut input = QueryCursor::from(r#"left."column x";"#);
    let column = crate::query_tokens::factory::new(Off)
        .column_reference(&mut input)
        .expect("qualified column");
    assert_eq!(column.column.as_ref(), "column x");
    assert_eq!(&<&str>::from(input), &";");
    let mut invalid = QueryCursor::from("token.?");
    let col = crate::query_tokens::factory::new(Off)
        .column_reference(&mut invalid)
        .expect("valid unqualified prefix");
    assert_eq!(col.column.as_ref(), "token");
    assert_eq!(&<&str>::from(invalid), &".?");
}

#[test]
fn words_stop_before_multibyte_or_punctuation_and_preserve_case() {
    for (input, expected) in [("A-9_é", "A-9_"), ("root.", "root"), ("_n:", "_n")] {
        let mut cursor = QueryCursor::from(input);
        assert_eq!(
            crate::query_tokens::factory::new(Off)
                .word(&mut cursor)
                .expect("word")
                .0,
            expected
        );
        assert_eq!(
            &<&str>::from(cursor),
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
        .call(&mut QueryCursor::from(text))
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
        reader.call(&mut QueryCursor::from("keep(from=)")),
        Err(GrammarFault::Backtrack)
    ));
    let snapshot = kit.snapshot().expect("balanced call parsing");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_ryoql::query_tokens::service::call"].calls, 2);
}

/// Use markers for names, calls and the select and where keywords.
struct MarkerTokens<T>(T);
impl<'i, T: QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>>
    QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault> for MarkerTokens<T>
{
    fn word(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        crate::ryo_ql_syntax::constants_test::read(input, |stream| '?'.void().parse_next(stream))?;
        Ok(BareWord("replacement"))
    }
    fn call(&self, input: &mut QueryCursor<'i>) -> Result<Call, GrammarFault> {
        crate::ryo_ql_syntax::constants_test::read(input, |stream| '~'.void().parse_next(stream))?;
        self.0.call(&mut QueryCursor::from("selected()"))
    }
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut ordinary = self.0.keyword(expected);
        move |input| {
            if expected == Keyword::Select {
                crate::ryo_ql_syntax::constants_test::read(input, |stream| {
                    "choose".map(BareWord).parse_next(stream)
                })
            } else if expected == Keyword::Where {
                crate::ryo_ql_syntax::constants_test::read(input, |stream| {
                    "when".map(BareWord).parse_next(stream)
                })
            } else {
                ordinary(input)
            }
        }
    }
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.0.mark(expected)
    }
    fn operand(&self, input: &mut QueryCursor<'i>) -> Result<WrittenOperand, GrammarFault> {
        self.0.operand(input)
    }
    fn function(&self, input: &mut QueryCursor<'i>) -> Result<WrittenApplied, GrammarFault> {
        self.0.function(input)
    }
    fn column_reference(
        &self,
        input: &mut QueryCursor<'i>,
    ) -> Result<ColumnReference, GrammarFault> {
        self.0.column_reference(input)
    }
    fn number(&self, input: &mut QueryCursor<'i>) -> Result<Integer, GrammarFault> {
        self.0.number(input)
    }
    fn name_or_string(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.0.name_or_string(input)
    }
    fn quoted(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.0.quoted(input)
    }
    fn string(&self, input: &mut QueryCursor<'i>) -> Result<WrittenLiteral, GrammarFault> {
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
        .line(&mut QueryCursor::from("let ? = ~;"))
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
    let mut input = QueryCursor::from(r#"choose * from "function" when kind="node""#);
    let Expression::Select(select) = reader.expression(&mut input).expect("selected keywords")
    else {
        panic!("expected a select expression");
    };
    assert_eq!(select.filters.len(), 1);
    assert_eq!(<&str>::from(input), "");
}

fn check(service: &impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>) {
    let mut source = QueryCursor::from("rows() tail");
    let _parsed = service.call(&mut source).expect("accepted");
    assert_eq!(<&str>::from(source), " tail");
    assert!(matches!(
        service.call(&mut QueryCursor::from("rows(")),
        Err(GrammarFault::Backtrack)
    ));
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(Off));
}
