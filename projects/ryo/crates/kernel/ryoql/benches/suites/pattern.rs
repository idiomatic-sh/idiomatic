//! Replay the captured structural projection for `pattern` and `pattern_parser` services.
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::pattern::{
    concepts::pattern_parser::{factory as parser_factory, interface::PatternParserServicePort},
    interface::PatternServicePort,
    types::{MatchRule, PatternError, PatternLibrary},
};
use ryo_ryoql::query_tokens;

/// One independently selected service replay.
pub(crate) struct PatternReplay;

impl ReplayCase<RecordingKit> for PatternReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.pattern");
    type Prepared = (String, RecordingKit);
    type Expected = String;
    type Output<'a> = Result<MatchRule, PatternError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        Ok(Preparation {
            prepared: (source, kit),
            expected: oracle.to_owned(),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let parser = ryo_ryoql::factory::new(
            query_tokens::factory::new(Off),
            PatternLibrary::empty(),
            state.1.clone(),
        );
        let program = PatternServicePort::parse_program(&parser, state.0.as_str().into())?;
        debug_assert_eq!(
            program.match_clauses.len(),
            1_usize,
            "captured structural projection must contain one match clause"
        );
        PatternServicePort::parse(&parser, state.0.as_str().into())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|rule| {
            rule.first.emit.as_ref() == expected && rule.first.root.properties.len() == 1
        });
        checks.check(
            "projection",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected structural projection"))
            },
        );
    }
}

/// Independently selected replay for the iterative pattern parser sub-concept.
pub(crate) struct PatternParserReplay;

impl ReplayCase<RecordingKit> for PatternParserReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.pattern_parser");
    type Prepared = (String, RecordingKit);
    type Expected = String;
    type Output<'a> = Result<MatchRule, PatternError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        Ok(Preparation {
            prepared: (source, kit),
            expected: oracle.to_owned(),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let parser = parser_factory::new(
            query_tokens::factory::new(Off),
            PatternLibrary::empty(),
            state.1.clone(),
        );
        let program = PatternParserServicePort::parse_program(&parser, state.0.as_str().into())?;
        debug_assert_eq!(
            program.match_clauses.len(),
            1_usize,
            "captured structural projection must contain one match clause"
        );
        PatternParserServicePort::parse_rule(&parser, state.0.as_str().into())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|rule| {
            rule.first.emit.as_ref() == expected && rule.first.root.properties.len() == 1
        });
        checks.check(
            "projection",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected structural projection"))
            },
        );
    }
}
