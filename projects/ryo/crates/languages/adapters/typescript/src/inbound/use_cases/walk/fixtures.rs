//! Test fixtures for the `walk` use case: fake ports and silent instruments.

use super::use_case::WalkPorts;
use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::outbound::embedded::fixtures::fake::EmbeddedFake;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;

use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::outbound::syntax::fixtures::fake::SyntaxFake;
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Silent `Instruments` implementation for `walk` unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkQuietInstruments;

impl Instruments for WalkQuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Distinguishes the selected vocabulary from the native grammar.
struct SelectedFields;

impl crate::domain::fields::interface::FieldsServicePort for SelectedFields {
    fn names(&self) -> ryo_language::FieldNames {
        ryo_language::FieldNames(vec![ryo_language::NameText::from("selected-field")])
    }
}

/// Builds a worker wired with `SyntaxFake`, `EmbeddedFake`, and `NotesFake`.
#[must_use = "constructs a fake-backed walk use case for unit tests"]
pub(crate) fn fake_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = WalkQuietInstruments,
    Scratch = super::use_case::TypeScriptScratch<()>,
> {
    host_walk(SyntaxFake, EmbeddedFake, EmbeddedFake)
}

/// Bind the test's parser and host adapters to the same walk as the standard fakes.
pub(super) fn host_walk<S>(
    syntax: S,
    vue: impl EmbeddedOutboundPort + 'static,
    svelte: impl EmbeddedOutboundPort + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = WalkQuietInstruments,
    Scratch = super::use_case::TypeScriptScratch<S::Projection>,
>
where
    S: ScriptParserServicePort<WalkQuietInstruments>,
{
    let keys = ryo_language::KeysService;
    let indexes = crate::domain::model::factory::new(WalkQuietInstruments, keys);
    super::factory::new(WalkPorts {
        fields: SelectedFields,
        indexes: indexes.clone(),
        fills: super::readers::fills::factory::new(
            WalkQuietInstruments,
            crate::factory::relation_readers(
                &WalkQuietInstruments,
                ryo_language::testing::dictionaries::factory::new(WalkQuietInstruments),
                crate::factory::tree_readers(
                    WalkQuietInstruments,
                    ryo_language::testing::dictionaries::factory::new(WalkQuietInstruments),
                    ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                        WalkQuietInstruments,
                    ))
                    .clone(),
                ),
                indexes,
                keys,
            ),
        ),
        language: crate::domain::language::factory::new(WalkQuietInstruments),
        views: crate::domain::file_view::factory::new(
            WalkQuietInstruments,
            ryo_language::testing::dictionaries::factory::new(WalkQuietInstruments),
            ryo_language::DiagnosticRowsService::new(
                WalkQuietInstruments,
                ryo_language::testing::dictionaries::factory::new(WalkQuietInstruments),
            ),
        ),
        syntax,
        vue,
        svelte,
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(
                crate::factory::tree_readers(
                    WalkQuietInstruments,
                    ryo_language::testing::dictionaries::factory::new(WalkQuietInstruments),
                    ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                        WalkQuietInstruments,
                    ))
                    .clone(),
                )
                .1,
                WalkQuietInstruments,
            ),
            codec: NotesFake,
        },
        instruments: WalkQuietInstruments,
    })
}
