//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> crate::ProviderWalk<
    impl SyntaxOutboundPort<QuietKit>,
    QuietKit,
    ryo_language::DecodedService,
    crate::SyntaxService<QuietKit>,
> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<QuietKit, ryo_language::FilesService<QuietKit>> {
    crate::build_project(QuietKit)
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
