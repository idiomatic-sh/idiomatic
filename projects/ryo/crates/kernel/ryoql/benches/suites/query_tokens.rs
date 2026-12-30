//! Replay captured lexical token scanning and verify the leading keyword.
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::query_tokens::{
    interface::QueryTokensServicePort, schema::QueryCursor, types::GrammarFault,
};

/// One independently selected lexical token replay.
pub(crate) struct QueryTokensReplay;

impl ReplayCase<RecordingKit> for QueryTokensReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.query_tokens");
    type Prepared = (String, RecordingKit);
    type Expected = String;
    type Output<'a> = Result<String, GrammarFault>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .to_owned();
        Ok(Preparation {
            prepared: (source, kit),
            expected: String::from("match"),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tokens = ryo_ryoql::query_tokens::factory::new(state.1.clone());
        let mut quoted_cursor = QueryCursor::from("\"q\"");
        let quoted = QueryTokensServicePort::quoted(&tokens, &mut quoted_cursor)?;
        debug_assert_eq!(quoted.0, "q", "quoted token must match fixture literal");
        let mut number_cursor = QueryCursor::from("42");
        let number = QueryTokensServicePort::number(&tokens, &mut number_cursor)?;
        debug_assert_eq!(i64::from(number), 42_i64, "numeric token must parse");
        let mut name_cursor = QueryCursor::from("ident");
        let named = QueryTokensServicePort::name_or_string(&tokens, &mut name_cursor)?;
        debug_assert_eq!(named.0, "ident", "name_or_string must parse identifier");
        let mut cursor = QueryCursor::from(state.0.as_str());
        QueryTokensServicePort::word(&tokens, &mut cursor).map(|word| word.0.to_owned())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.as_ref().is_ok_and(|word| word == expected);
        checks.check(
            "leading-word",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected leading keyword"))
            },
        );
    }
}
