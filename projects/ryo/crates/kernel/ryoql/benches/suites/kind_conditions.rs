//! Attribute real captured filter words, including ambiguous matches across fragment calls.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::kind_conditions::interface::KindConditionsServicePort;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_tokens::types::{Attribution, QuerySourceId};

/// Prepared input together with the four corpus-specific filter words to locate.
pub(crate) struct ConditionInput<I: CheckServicePort> {
    /// Checker and documents restored from the capture.
    input: Input<I>,
    /// Four probe words authenticated for this corpus.
    words: [String; 4],
}
/// Replay checked comparison locations in original product order.
pub(crate) struct ConditionsReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for ConditionsReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.conditions");
    type Prepared = ConditionInput<I>;
    type Expected = ([String; 4], Vec<String>);
    type Output<'a> = Vec<Result<(QuerySourceId, [Attribution; 4]), CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = check::restore(capture, kit, "conditions")?;
        let words = crate::fixtures::mutations(capture)?.conditions_words;
        Ok(Preparation {
            prepared: ConditionInput {
                input: data.prepared,
                words: words.clone(),
            },
            expected: (words, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let words = &state.words;
        check::checked(&mut state.input)
            .into_iter()
            .map(|result| {
                result.map(|query| {
                    let locations = words
                        .each_ref()
                        .map(|word| state.input.checker.locate(&query, word.as_str().into()));
                    (query.source, locations)
                })
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (words, expected_rows) = expected;
        let mut found = Vec::new();
        for result in actual {
            match result {
                Ok((id, locations)) => {
                    for (word, location) in words.iter().zip(locations) {
                        found.push(match location {
                            Attribution::Located(origin) => format!(
                                "conditions\t{id}\t{word}\t{}\t{}\t{}",
                                origin.source_id,
                                usize::from(origin.span.start),
                                usize::from(origin.span.end)
                            ),
                            Attribution::Unlocated => {
                                format!("conditions\t{id}\t{word}\tunlocated")
                            }
                        });
                    }
                }
                Err(error) => found.push(error.to_string()),
            }
        }
        check::matches_rows(
            checks,
            "unique-and-ambiguous-kind-sites",
            expected_rows,
            &found,
        );
    }
}

/// A single location request over the first linked document in the capture.
pub(crate) struct LocationInput<I: CheckServicePort> {
    /// Checker retaining the recorder selected by the replay runner.
    checker: I,
    /// Linking and admission finish before the location clock starts.
    query: CheckedQuery,
    /// The captured comparison spelling.
    word: String,
}

/// Measure a unique kind comparison's source attribution.
pub(crate) struct LocationReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for LocationReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.locate");
    type Prepared = LocationInput<I>;
    type Output<'a> = Attribution;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = check::restore(capture, kit, "locate")?;
        let request = data
            .prepared
            .requests
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing query for source attribution"))?;
        let checker = data.prepared.checker;
        let query = checker
            .check(request)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let word = crate::fixtures::text(capture, "controls/locate.word")?
            .trim()
            .to_owned();
        Ok(Preparation {
            prepared: LocationInput {
                checker,
                query,
                word,
            },
            expected: data.expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .checker
            .locate(&state.query, state.word.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_conditions(expected, actual, checks);
    }
}
/// Compare recorded observations for both readers.
pub(crate) fn verify_conditions(
    expected: &[String],
    actual: Attribution,
    checks: &mut OracleChecks,
) {
    let row = match actual {
        Attribution::Located(origin) => format!(
            "locate\t{}\t{}\t{}",
            origin.source_id,
            usize::from(origin.span.start),
            usize::from(origin.span.end)
        ),
        Attribution::Unlocated => String::from("locate\tunlocated"),
    };
    check::matches_rows(checks, "comparison-location", expected, &[row]);
}

/// Directly measure attribution on the already checked program. The existing
/// location replay keeps the checker path and its original clock.
pub(crate) struct SiteReplay;
impl<K: Instruments, I: KindConditionsServicePort + 'static> ReplayCase<K, I> for SiteReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.condition-site");
    type Prepared = (I, WrittenProgram, String);
    type Output<'a> = Attribution;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = <LocationReplay as ReplayCase<K, _>>::prepare(capture, check::checker(Off))?;
        Ok(Preparation {
            prepared: (kit, data.prepared.query.linked, data.prepared.word),
            expected: data.expected,
        })
    }
    fn run((locator, program, word): &mut Self::Prepared) -> Self::Output<'_> {
        locator.located(program, word.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_conditions(expected, actual, checks);
    }
}
