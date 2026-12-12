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
        let kit = kit.at_point("ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target");
        Ok(Preparation {
            prepared: (text("source.txt")?, text("target.txt")?, kit),
            expected: capture.file("resolved.txt")?.to_vec(),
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

use ryo_language::author::concepts::notes::service::NoteAssignmentService;
use ryo_language::{NameNote, Noted, Notes as _, NotesService, Symbol, Symbols};

/// Assign the second captured note after seeding the first one outside the measured operation.
pub(crate) struct NoteReplay;

impl ReplayCase<RecordingKit> for NoteReplay {
    const OPERATION: OperationId = OperationId::new("language.notes.assign");
    type Prepared = (Symbols, Symbol, NameNote, ComponentKit);
    type Expected = [u8; 6];
    type Output<'a> = &'a Symbols;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let &[seed, initial, index, value] = capture.file("writes.bin")? else {
            return Err(ReplayError::new(
                "expected two byte-sized symbol and note pairs",
            ));
        };
        let mut symbols = Symbols::default();
        NotesService.set_note(
            &mut symbols,
            Symbol::from(u32::from(seed)),
            NameNote::from(u32::from(initial)),
        );
        let expected = capture
            .file("notes.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected six indexed notes {error}")))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::notes::service::NoteAssignmentService.set_note",
        );
        Ok(Preparation {
            prepared: (
                symbols,
                Symbol::from(u32::from(index)),
                NameNote::from(u32::from(value)),
                kit,
            ),
            expected,
        })
    }

    fn run((symbols, name, value, kit): &mut Self::Prepared) -> Self::Output<'_> {
        NoteAssignmentService::new(kit).set_note(symbols, *name, *value);
        symbols
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let observed = [0_u32, 1, 2, 3, 4, 5]
            .map(|at| u32::from(NotesService.note_of(actual, Symbol::from(at))));
        checks.check(
            "indexed-notes",
            (observed == expected.map(u32::from))
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("observed indexed notes {observed:?}"))),
        );
        checks.check(
            "listed-words",
            (NotesService.has_noted_words(actual) == Noted::Nothing)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new("indexed note unexpectedly appended a listed word")
                }),
        );
    }
}
