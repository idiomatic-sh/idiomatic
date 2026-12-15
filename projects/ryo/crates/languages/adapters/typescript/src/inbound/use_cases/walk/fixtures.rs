//! Test fixtures for the `walk` use case: fake ports and silent instruments.

use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::outbound::embedded::fixtures::fake::EmbeddedFake;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;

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
    selected_worker(
        WalkQuietInstruments,
        syntax,
        vue,
        svelte,
        SelectedFields,
        indexes,
    )
}

/// Keep the selected parser and host readers on the full worker path.
pub(super) fn selected_worker<I, S>(
    kit: I,
    syntax: S,
    vue: impl EmbeddedOutboundPort + 'static,
    svelte: impl EmbeddedOutboundPort + 'static,
    fields: impl crate::domain::fields::interface::FieldsServicePort + Send + Sync + 'static,
    indexes: impl crate::domain::model::interface::ModelServicePort<Instruments = I>,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = I,
    Scratch = super::use_case::TypeScriptScratch<S::Projection>,
>
where
    I: Instruments,
    S: ScriptParserServicePort<I>,
{
    let words = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let lookup = ryo_language::FileTrees::lookup(&trees);
    super::factory::new(
        kit.clone(),
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(kit.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(kit, words.clone()),
                relations: ryo_language::FlowRoles {
                    keys: ryo_language::KeysService,
                    flow_source: ryo_language::LosslessTreesService,
                },
            },
            constructors: (
                move |_, _, _, _| syntax,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                (move |_| vue, move |_| svelte),
                |_| NotesFake,
                crate::domain::file_view::factory::new,
                crate::domain::syntax_reading::factory::new,
                move |_| fields,
                move |_, _| indexes,
                crate::domain::field_placing::factory::new,
                crate::domain::field_holding::factory::new,
                crate::domain::numbered_fields::factory::new,
                crate::domain::fact_notes::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}
