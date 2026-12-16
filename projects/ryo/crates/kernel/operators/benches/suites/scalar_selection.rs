//! Select the historical prefix and suffix operations and check their identities separately.
use super::compare::{PredicateInput, prefix_inputs};
use crate::fixtures;
use ryo_operators::compare::concepts::scalar_selection;
use ryo_operators::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::compare::types::Function;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use std::path::Path;

/// Only the selected leaf can claim these calls.
const POINT: &str = "ryo_operators::compare::concepts::scalar_selection::service::select";

/// Register both historical directions so a constant selector cannot pass.
pub(crate) fn register(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    suite.run_with::<ScalarSelectionReplay, _>(&Capture::manifest(&root.join("affix")), |kit| {
        scalar_selection::factory::new(kit.at_batch_point(POINT))
    })?;
    suite.run_with::<SuffixReplay, _>(&Capture::manifest(&root.join("ends_with")), |kit| {
        scalar_selection::factory::new(kit.at_point(POINT))
    })?;
    Ok(())
}

/// Select the authored affix function once for each historical predicate.
struct ScalarSelectionReplay;

impl Counterexample<ScalarSelectionReplay> for Function {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = if *self == Function::EndsWith {
            Function::StartsWith
        } else {
            Function::EndsWith
        };
        Ok(())
    }
}

impl<S: ScalarSelectionServicePort + 'static> ReplayCase<RecordingKit, S>
    for ScalarSelectionReplay
{
    const OPERATION: OperationId = OperationId::new("compare.select-function");
    type Prepared = (S, [Function; 2]);
    type Expected = [Function; 2];
    type Output<'a> = [Function; 2];

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, answers) =
            prefix_inputs(capture, <Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        // Each saved answer distinguishes prefix from suffix on the same two spellings.
        let expected = rows
            .iter()
            .zip(answers)
            .map(|([name, left, right], answer)| {
                if name != &answer.name {
                    return Err(fixtures::err("mismatched historical affix assertion"));
                }
                match (
                    left.starts_with(right) == answer.holds,
                    left.ends_with(right) == answer.holds,
                ) {
                    (true, false) => Ok(Function::StartsWith),
                    (false, true) => Ok(Function::EndsWith),
                    _ => Err(fixtures::err("ambiguous historical affix identity")),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Preparation {
            prepared: (kit, [Function::StartsWith; 2]),
            expected: expected.try_into().map_err(|cases: Vec<Function>| {
                fixtures::err(format!("expected both affix cases, got {}", cases.len()))
            })?,
        })
    }

    fn run((selection, functions): &mut Self::Prepared) -> Self::Output<'_> {
        functions.map(|function| selection.select(function))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "function-identities",
            if &actual == expected {
                Ok(())
            } else {
                Err(fixtures::err(format!(
                    "expected {expected:?}, got {actual:?}"
                )))
            },
        );
    }
}

/// The original suffix bind selects exactly one scalar implementation.
struct SuffixReplay;
impl Counterexample<SuffixReplay> for Function {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = Function::StartsWith;
        Ok(())
    }
}

impl<S: ScalarSelectionServicePort + 'static> ReplayCase<RecordingKit, S> for SuffixReplay {
    const OPERATION: OperationId = OperationId::new("compare.select-suffix");
    type Prepared = S;
    type Expected = Function;
    type Output<'a> = Function;

    fn prepare(capture: &Capture, kit: S) -> Result<Preparation<S, Function>, ReplayError> {
        let input: PredicateInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answers: Vec<bool> =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)? != 1
            || !input
                .subjects
                .iter()
                .map(|word| word.ends_with(&input.right))
                .eq(answers.iter().copied())
            || input
                .subjects
                .iter()
                .map(|word| word.starts_with(&input.right))
                .eq(answers.iter().copied())
        {
            return Err(fixtures::err(
                "historical verdicts must distinguish suffix from prefix",
            ));
        }
        Ok(Preparation {
            prepared: kit,
            expected: Function::EndsWith,
        })
    }

    fn run(state: &mut S) -> Function {
        state.select(Function::EndsWith)
    }

    fn verify<'a>(expected: &Function, actual: Function, checks: &mut OracleChecks)
    where
        S: 'a,
    {
        checks.check(
            "suffix-identity",
            if actual == *expected {
                Ok(())
            } else {
                Err(fixtures::err(format!(
                    "expected {expected:?}, got {actual:?}"
                )))
            },
        );
    }
}
