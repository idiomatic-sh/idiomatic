//! Test fixtures for the `walk` use case: fake ports and silent instruments.
use crate::domain::buffers::types::TypeScriptBuffers;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::model::interface::ModelServicePort;
use crate::outbound::embedded::fixtures::fake::EmbeddedFake;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::outbound::syntax::fixtures::fake::SyntaxFake;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

use crate::outbound::syntax_tree::fixtures::fake::SyntaxTreeFake;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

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

impl FieldsServicePort for SelectedFields {
    fn names(&self) -> FieldNames {
        FieldNames(vec![ryo_language::NameText::from("selected-field")])
    }
}

/// Builds a worker wired with `SyntaxFake`, `EmbeddedFake`, and `NotesFake`.
#[must_use = "constructs a fake-backed walk use case for unit tests"]
pub(crate) fn fake_walk() -> impl WalkProviderServicePort<
    Instruments = WalkQuietInstruments,
    Scratch: AsMut<TypeScriptBuffers<()>>,
> {
    host_walk(SyntaxFake, EmbeddedFake, EmbeddedFake)
}

/// Bind the test's parser and host adapters to the same walk as the standard fakes.
pub(super) fn host_walk<S>(
    syntax: S,
    vue: impl EmbeddedOutboundPort + 'static,
    svelte: impl EmbeddedOutboundPort + 'static,
) -> impl WalkProviderServicePort<
    Instruments = WalkQuietInstruments,
    Scratch: AsMut<TypeScriptBuffers<S::Projection>>,
>
where
    S: SyntaxOutboundPort
        + SyntaxReadServicePort<WalkQuietInstruments, Scratch = ParserScratch<S::Projection>>,
{
    let keys = ryo_language::author::concepts::keys::factory::new(WalkQuietInstruments);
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
    fields: impl FieldsServicePort + Send + Sync + 'static,
    indexes: impl ModelServicePort<Instruments = I>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch: AsMut<TypeScriptBuffers<S::Projection>>>
where
    I: Instruments,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
{
    let words = ryo_provider_fixtures::dictionaries(kit.clone());
    let trees = ryo_provider_fixtures::trees(kit.clone());
    let lookup = FileTrees::lookup(&trees);
    super::factory::new(
        kit.clone(),
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(kit.clone()),
                source: crate::lib_test::wiring::source(kit.clone()),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    kit.clone(),
                    words.clone(),
                    ryo_provider_fixtures::cells(kit.clone()),
                ),
                relations: FlowRoles {
                    flow_words: ryo_language::author::concepts::flow::factory::new(kit.clone()),
                    terms: ryo_provider_fixtures::terms(kit.clone()),
                    keys: ryo_language::author::concepts::keys::factory::new(kit.clone()),
                    flow_source: crate::lib_test::wiring::source(kit.clone()),
                    decoded: ryo_language::author::concepts::decoded::factory::new(kit),
                },
            },
            constructors: (
                move |_, _, _, _, _| syntax,
                |_, _| SyntaxTreeFake,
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
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}
