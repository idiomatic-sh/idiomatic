//! Replay preparation and checks for authoring contracts.

use crate::author_fixture;
use crate::connection_fake::DiagnosticBatch;
use crate::language_capture::{self, AuthorObserved, AuthorPrepared};

use instrumentation::Instruments;
use ryo_language::author::concepts::key_classes::interface::KeyClassesServicePort;
use std::hash::Hash;

use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Elements;

use ryo_language::author::concepts::keys::types::{
    KeyBatch, KeyStep, RetainedKeyIndex, ShapeWord, StructuralKeySlot, StructuralKeySlots,
};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_relations::cells::types::FileId;

use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{Count, Position};

use ryo_tree::trees::interface::TreesServicePort as FileTrees;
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
        StructuralKeySlots,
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
        file.populate_file(&mut elements, &mut Symbols::default());
        let count = Count::from(author_fixture::reads().positions(&elements).count());
        Ok(Preparation {
            prepared: (
                elements,
                RetainedKeyIndex::default(),
                StructuralKeySlots::default(),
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
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure(state)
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
/// Project the captured parser diagnostic of the last file in each corpus.
pub(crate) struct DiagnosticsReplay;
impl<D: Dictionaries, T: FileTrees> ReplayCase<RecordingKit, (ComponentKit, D, T)>
    for DiagnosticsReplay
{
    const OPERATION: OperationId = OperationId::new("language.diagnostics.rows");
    type Prepared = (
        T::File,
        FileId,
        Dictionary,
        DiagnosticBatch,
        ComponentKit,
        D,
    );
    type Output<'a> = (&'a DiagnosticBatch, &'a Dictionary);
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            1,
        )?;

        let (tree, id, expected) = crate::connection_fake::diagnostic_input(&trees, capture)?;
        let words = dictionaries.layer(&FrozenDictionary::default());
        Ok(Preparation {
            prepared: (
                tree,
                id,
                words,
                DiagnosticBatch::default(),
                kit,
                dictionaries,
            ),
            expected,
        })
    }
    fn run((tree, file, words, rows, kit, dictionaries): &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure::<D, T>(tree, file, words, rows, kit, dictionaries)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (rows, words) = actual;
        checks.check(
            "diagnostic-rows",
            rows.decoded(words).and_then(|decoded| {
                (decoded == *expected)
                    .then_some(())
                    .ok_or_else(|| ReplayError::new("diagnostic IDs, spans or spellings differ"))
            }),
        );
        checks.check(
            "complete-batch",
            (!rows.incomplete)
                .then_some(())
                .ok_or_else(|| ReplayError::new("unexpected partial report")),
        );
    }
}

/// Replay language author across all files in each of the four standard corpora.
pub(crate) struct AuthorReplay;

impl<I> ReplayCase<I> for AuthorReplay
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("language.author.build_and_index");
    type Prepared = AuthorPrepared;
    type Expected = AuthorObserved;
    type Output<'a> = AuthorObserved;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = language_capture::decode_capture(capture)?;
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
        // These controls exercise contract cases outside the timed capture.
        let first_file = fixture
            .files
            .first()
            .ok_or_else(|| ReplayError::new("author capture requires at least one file"))?;
        Self::verify_controls(first_file)?;
        let expected = AuthorObserved::expected(&fixture);
        Ok(Preparation {
            prepared: AuthorPrepared::from(fixture),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (name, wanted, observed) in expected.comparisons(actual) {
            checks.check(
                name,
                (wanted == observed).then_some(()).ok_or_else(|| {
                    ReplayError::new(format!(
                        "author {name} mismatch: expected {wanted}, observed {observed}"
                    ))
                }),
            );
        }
    }
}

impl Counterexample<AuthorReplay> for AuthorObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<AuthorReplay>::change(&mut self.elements)
    }
}

/// Lend the corpus buffers to the selected worker.
pub(crate) fn bind<'a, S, Word, B>(
    worker: &'a S,
    index: &'a mut RetainedKeyIndex<Position, Word>,
    classes: &'a mut StructuralKeySlots,
    build: B,
) -> S::Session<'a, Word, B>
where
    S: KeyClassesServicePort,
    Word: Clone + Eq + Hash + 'a,
    B: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep + 'a,
{
    S::Session::from((worker, index, classes, build))
}
