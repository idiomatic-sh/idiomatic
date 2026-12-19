//! Measure selection of a loader from already configured collaborators.
use super::load;
use super::load::LoadExpected;
use crate::fixtures;
use crate::fixtures::CorpusInputs;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_replay::Capture;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use ryo_replay::Suite;
use std::io::Write;
use std::marker::PhantomData;
use std::path::Path;

/// Each sample owns a fresh selector and returns its loader to the verifier.
pub(crate) fn register(suite: &mut Suite<impl Write>, dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<SelectionReplay<_, _>, _>(dir, |kit: RecordingKit| {
        let selected = crate::composition::load(fixtures::loader_parts(
            kit.at_point("ryo_programs::selection::service::loader"),
        ));
        move || selected.loader()
    })
}

/// Only service construction runs under the sample collector.
struct SelectionReplay<F, L>(PhantomData<(F, L)>);
impl<F, L> ReplayCase<RecordingKit, F> for SelectionReplay<F, L>
where
    F: FnOnce() -> L + 'static,
    L: LoadServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("programs.select-loader");
    type Prepared = (Option<F>, CorpusInputs);
    type Expected = LoadExpected;
    type Output<'a> = (Option<L>, &'a CorpusInputs);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load::load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: (Some(kit), inputs),
            expected,
        })
    }
    fn run((select, inputs): &mut Self::Prepared) -> Self::Output<'_> {
        (select.take().map(|build| build()), inputs)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (service, inputs) = actual;
        match service {
            Some(loader) => load::verify_load(
                expected,
                &fixtures::run_corpus_load(&loader, inputs),
                checks,
            ),
            None => checks.check(
                "load-summary",
                Err(ReplayError::new("each sample needs a fresh selector")),
            ),
        }
    }
}
