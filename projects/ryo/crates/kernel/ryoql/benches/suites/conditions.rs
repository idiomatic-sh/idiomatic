//! Attribute real captured filter words, including ambiguous matches across fragment calls.
use super::check::{Input, checked, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Attribution, Check as _, QuerySourceId};
use std::marker::PhantomData;
/// Prepared input together with the four corpus-specific filter words to locate.
pub(crate) struct ConditionInput<I: Instruments> {
    /// Checker and documents restored from the capture.
    input: Input<I>,
    /// Four probe words authenticated for this corpus.
    words: [String; 4],
}
/// Replay checked comparison locations in original product order.
pub(crate) struct ConditionsReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ConditionsReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.conditions");
    type Prepared = ConditionInput<I>;
    type Expected = ([String; 4], Vec<String>);
    type Output<'a> = Vec<Result<(QuerySourceId, [Attribution; 4]), ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = restore(capture, kit, "conditions")?;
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
        checked(&mut state.input)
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
        super::check::matches_rows(
            checks,
            "unique-and-ambiguous-kind-sites",
            expected_rows,
            &found,
        );
    }
}
