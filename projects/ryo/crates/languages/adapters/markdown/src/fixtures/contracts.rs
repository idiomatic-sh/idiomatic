//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::MarkdownScratch;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use ryo_language::walk::interface::WalkUseCase;

/// The `walk` use case over the language's real `pulldown_cmark` adapter.
#[must_use = "builds the concrete Markdown walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkUseCase<Instruments = QuietKit, Scratch = MarkdownScratch> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for crate unit tests.
#[must_use = "builds the concrete Markdown project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<
    QuietKit,
    ryo_language::FilesService<QuietKit>,
    ryo_language::ProjectContextService,
> {
    crate::build_project(QuietKit)
}

/// Syntax operations for component fixtures.
pub(crate) fn view() -> crate::domain::file_view::service::FileViewService<
    QuietKit,
    ryo_language::CellsService,
    ryo_language::TargetsService,
> {
    crate::domain::file_view::service::FileViewService::new(
        QuietKit,
        ryo_language::CellsService,
        ryo_language::TargetsService,
    )
}

/// Parser with the same token recorder and source policy as the provider.
pub(crate) fn parser() -> impl crate::outbound::syntax::interface::SyntaxOutboundPort<QuietKit> {
    crate::outbound::syntax::factory::pulldown_cmark(
        QuietKit,
        view(),
        ryo_language::SourceTextService::owned(QuietKit),
        crate::SyntaxService::new(QuietKit),
    )
}

/// Compare the selected grammar's actual field codes with its published name table.
pub(crate) fn check_field_codes(
    grammar: &impl crate::domain::syntax::interface::Syntax,
    fields: &ryo_language::FieldNames,
) {
    use crate::domain::syntax::types::Field;
    use strum::IntoEnumIterator as _;
    assert_eq!(fields.0.len(), Field::iter().len());
    for field in Field::iter() {
        let code = usize::from(u16::from(grammar.field_bits(field)));
        assert_eq!(
            fields.0.get(code),
            Some(&grammar.field_name(field)),
            "field {field:?} at code {code}"
        );
    }
}

/// The replay oracle supplies the independently transcribed production spellings.
pub(crate) fn check_production_fields(fields: &ryo_language::FieldNames) {
    let expected = include_str!("../../tests/fixtures/field_names/expected.txt");
    assert_eq!(
        fields.0,
        expected
            .lines()
            .map(ryo_language::NameText::from)
            .collect::<Vec<_>>()
    );
}
