//! Reverse structural key classification.
use super::populate_file;
use crate::author_fixture;
use crate::language_capture;
use instrumentation::Off;
use ryo_language::{
    Count, ElementReads as _, Elements, KeyBatch, KeyBatches as _, Position, RetainedKeyIndex,
    ShapeWord, StructuralKeySlot, Symbols,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
/// Reverse structural keys of one captured file, checked against the pinned class vector.
pub(crate) struct KeyReplay<const CLEAR: bool = false>;
impl<const CLEAR: bool> ReplayCase<RecordingKit> for KeyReplay<CLEAR> {
    const OPERATION: OperationId = OperationId::new(if CLEAR {
        "language.keys.clear"
    } else {
        "language.keys.classify"
    });
    type Prepared = (
        Elements,
        RetainedKeyIndex<Position, ShapeWord>,
        Vec<StructuralKeySlot>,
        Count,
        ComponentKit,
    );
    type Output<'a> = (KeyBatch, &'a [StructuralKeySlot]);
    type Expected = Vec<Option<u32>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let (file, expected) = language_capture::shape_input(capture)?;
        let mut elements = Elements::default();
        populate_file(&mut elements, &mut Symbols::default(), &file);
        let count = Count::from(author_fixture::reads().positions(&elements).count());
        Ok(Preparation {
            prepared: (
                elements,
                RetainedKeyIndex::default(),
                Vec::new(),
                count,
                kit.at_point(if CLEAR {
                    "ryo_language::author::concepts::keys::service::KeysService.clear_keys"
                } else {
                    "language.keys.classify"
                }),
            ),
            expected,
        })
    }
    fn run((elements, index, classes, count, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let keys = ryo_language::author::concepts::keys::factory::new(kit.clone());
        let state = ryo_language::author::concepts::key_classes::factory::new(
            kit.clone(),
            keys.clone(),
            index,
            classes,
            |at, index, assigned| {
                language_capture::describe_key(&keys, elements, at, index, assigned)
            },
        )
        .classify(*count);
        (state, classes)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (state, classes): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "complete",
            (state == KeyBatch::Complete)
                .then_some(())
                .ok_or_else(|| ReplayError::new("incomplete key pass")),
        );
        checks.check(
            "representatives",
            language_capture::verify_keys(classes, expected),
        );
    }
}
