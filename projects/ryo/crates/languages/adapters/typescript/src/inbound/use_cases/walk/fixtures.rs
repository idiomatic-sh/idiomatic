//! Test fixtures for the `walk` use case: fake ports and silent instruments.

use super::use_case::{EmbeddedReaders, WalkPorts};
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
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

/// Builds a `TypeScriptWalk` wired with `SyntaxFake`, `EmptyEmbeddedReaders`, and `NotesFake`.
#[must_use = "constructs a fake-backed walk use case for unit tests"]
pub(crate) fn fake_walk()
-> impl ryo_language::walk::interface::WalkUseCase<Instruments = WalkQuietInstruments> {
    TypeScriptWalk {
        ports: WalkPorts {
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                WalkQuietInstruments,
                crate::name_facts(WalkQuietInstruments),
            ),
            language: crate::domain::language::service::LanguageService::new(WalkQuietInstruments),
            views: FileViewService.opener(WalkQuietInstruments),
            model: crate::domain::model::service::ModelService,
            syntax: SyntaxFake,
            embedded: EmptyEmbeddedReaders,
            notes: WalkNotes {
                facts: FactNotesService::new(
                    crate::name_facts(WalkQuietInstruments),
                    WalkQuietInstruments,
                ),
                codec: NotesFake,
            },
            instruments: WalkQuietInstruments,
        },
    }
}
