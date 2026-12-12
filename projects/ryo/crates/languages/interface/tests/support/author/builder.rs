//! Prepare independent author requests, invoke the public author services and check their answers.
use crate::language_capture::check_operation_count;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

use ryo_language::author::concepts::targets::service::TargetResolutionService;
use ryo_language::{NameText, ResolvedTarget, SourcePath, Targets as _, WrittenTarget};

/// Resolve a written link against the source path, retaining query and fragment exactly.
pub(crate) struct TargetReplay;

impl ReplayCase<RecordingKit> for TargetReplay {
    const OPERATION: OperationId = OperationId::new("language.targets.resolve");
    type Prepared = (String, String, ComponentKit);
    type Expected = Vec<u8>;
    type Output<'a> = ResolvedTarget;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let text = |path: &str| -> Result<String, ReplayError> {
            String::from_utf8(capture.file(path)?.to_vec())
                .map_err(|error| ReplayError::new(error.to_string()))
        };
        Ok(Preparation{
            prepared:(text("source.txt")?,text("target.txt")?,kit.at_point("ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target")),
            expected:capture.file("resolved.txt")?.to_vec(),
        })
    }

    fn run((source, written, kit): &mut Self::Prepared) -> Self::Output<'_> {
        TargetResolutionService::new(kit).resolve_target(
            SourcePath::from(source.as_str()),
            WrittenTarget(NameText::from(written.as_str())),
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "resolved-target",
            (actual.as_ref().as_bytes() == expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("wrong link destination {actual:?}"))),
        );
    }
}
