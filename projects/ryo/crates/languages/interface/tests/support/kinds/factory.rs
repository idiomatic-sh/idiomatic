//! Requests for the shared language author operations.
use crate::language_capture;
use ryo_language::author::concepts::kind_index::interface::KindIndexServicePort as _;
use ryo_language::connection::concepts::vocabulary::types::WalkKinds;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::table::types::NameText;

/// A grammar can assign several codes the same spelling.
pub(crate) struct KindReplay;

impl ReplayCase<RecordingKit> for KindReplay {
    const OPERATION: OperationId = OperationId::new("language.kinds.collect");
    type Prepared = (Vec<&'static str>, ComponentKit);
    type Expected = String;
    type Output<'a> = WalkKinds;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let vocabulary = ["equals", "space", "document", "word"];
        let names = capture
            .file("codes.bin")?
            .iter()
            .map(|code| {
                vocabulary
                    .get(usize::from(*code))
                    .copied()
                    .ok_or_else(|| ReplayError::new("unknown kind spelling"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let expected = std::str::from_utf8(capture.file("names.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .to_owned();
        let kit = kit.at_point(
            "ryo_language::author::concepts::kind_index::service::KindIndexService.collect_names",
        );
        Ok(Preparation {
            prepared: (names, kit),
            expected,
        })
    }

    fn run((names, kit): &mut Self::Prepared) -> Self::Output<'_> {
        ryo_language::author::concepts::kind_index::factory::new(kit.clone())
            .collect_names(names.iter().copied().map(NameText::from))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let names = actual.0.into_iter().map(<&str>::from);
        checks.check(
            "ordered-kinds",
            if names.eq(expected.lines()) {
                Ok(())
            } else {
                Err(ReplayError::new("kind spelling order differs"))
            },
        );
    }
}
