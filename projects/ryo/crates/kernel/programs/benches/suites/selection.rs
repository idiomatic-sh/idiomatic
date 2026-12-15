//! Measure selection of a loader from already configured collaborators.
use super::load::{LoadExpected, load_case, verify_load};
use crate::fixtures::{CorpusInputs, loader_parts, run_corpus_load};
use ryo_programs::LoadedRules;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::marker::PhantomData;

/// Delay only the selected construction and its subsequent oracle-producing use.
pub(crate) fn prepare_loader(
    kit: &RecordingKit,
) -> impl FnOnce(&CorpusInputs) -> LoadedRules + use<> {
    let selected = ryo_programs::factory::new(loader_parts(
        kit.at_point("ryo_programs::selection::service::loader"),
    ));
    move |inputs| run_corpus_load(&selected.loader(), inputs)
}

/// One loader selected per captured request. Only construction contributes to the clock.
pub(crate) struct SelectionReplay<F>(PhantomData<F>);
impl<F> ReplayCase<RecordingKit, F> for SelectionReplay<F>
where
    F: FnOnce(&CorpusInputs) -> LoadedRules + 'static,
{
    const OPERATION: OperationId = OperationId::new("programs.select-loader");
    type Prepared = (Option<F>, CorpusInputs);
    type Expected = LoadExpected;
    type Output<'a> = Result<LoadedRules, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: (Some(kit), inputs),
            expected,
        })
    }
    fn run((select, inputs): &mut Self::Prepared) -> Self::Output<'_> {
        select
            .take()
            .map(|selected| selected(inputs))
            .ok_or_else(|| ReplayError::new("each sample must own a fresh selector"))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(loaded) => verify_load(expected, &loaded, checks),
            Err(error) => checks.check("load-summary", Err(error)),
        }
    }
}
