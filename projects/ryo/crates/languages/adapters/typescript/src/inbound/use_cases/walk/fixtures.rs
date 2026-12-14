//! Test fixtures for the `walk` use case: fake ports and silent instruments.

use super::use_case::{EmbeddedReaders, WalkPorts};

use crate::domain::syntax::types::Stretch;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::outbound::syntax::fixtures::fake::SyntaxFake;
use ryo_language::{
    ByteSlice, Instruments, MeasurementCount, OutcomeName, PointName, Recognition, SourcePath,
};

/// Silent `Instruments` implementation for `walk` unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkQuietInstruments;

impl Instruments for WalkQuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Embedded readers double that claims no embedded markup format.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EmptyEmbeddedReaders;

impl EmbeddedReaders for EmptyEmbeddedReaders {
    fn claims(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn stretches<'a>(
        &self,
        _path: SourcePath<'_>,
        _source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>> {
        None
    }
}

/// Distinguishes the selected vocabulary from the native grammar.
struct SelectedFields;

impl crate::domain::fields::interface::FieldsServicePort for SelectedFields {
    fn names(&self) -> ryo_language::FieldNames {
        ryo_language::FieldNames(vec![ryo_language::NameText::from("selected-field")])
    }
}

/// Builds a worker wired with `SyntaxFake`, `EmptyEmbeddedReaders`, and `NotesFake`.
#[must_use = "constructs a fake-backed walk use case for unit tests"]
pub(crate) fn fake_walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = WalkQuietInstruments> {
    super::factory::new(WalkPorts {
        fields: SelectedFields,
        indexes: crate::domain::model::factory::new(
            WalkQuietInstruments,
            ryo_language::KeysService,
        ),
        fills: super::readers::fills::factory::new(
            WalkQuietInstruments,
            crate::factory::relation_readers(
                &WalkQuietInstruments,
                crate::factory::tree_readers(WalkQuietInstruments),
                crate::domain::model::factory::new(WalkQuietInstruments, ryo_language::KeysService),
            ),
        ),
        language: crate::domain::language::factory::new(WalkQuietInstruments),
        views: crate::domain::file_view::factory::new(WalkQuietInstruments),
        syntax: SyntaxFake,
        embedded: EmptyEmbeddedReaders,
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(
                crate::factory::tree_readers(WalkQuietInstruments).1,
                WalkQuietInstruments,
            ),
            codec: NotesFake,
        },
        instruments: WalkQuietInstruments,
    })
}
