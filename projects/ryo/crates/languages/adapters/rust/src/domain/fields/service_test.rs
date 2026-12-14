//! Unit tests for the `fields` domain service.

use super::interface::{ClassifyFields as _, Fields as _};
use super::service::FieldsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::labels::service::LabelsService;
use crate::domain::labels::types::Field;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::Fillers as _;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};
use strum::IntoEnumIterator as _;

/// Scenarios exercising `FieldsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Verifies `names()` contains the `name` field and `field_of` assigns it to a `Fn`'s `Name`.
    FunctionNameField,
}

/// Case table for `fields`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("assigns_name_field_to_function_name_node"),
    word: Word::Succeeds,
    input: || Scenario::FunctionNameField,
    expect: Expect::Value("name,found"),
}];

/// Runs one `fields` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::FunctionNameField => {
            let piece =
                tree_of("fn f() {}").unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let fields = FieldsService::new(LabelsService);
            let has_name = ElementReadsService
                .positions(&elements)
                .any(|pos| fields.field_of(&tree, pos) == Field::Name);
            let code = usize::from(u16::from(fields.field_bits(Field::Name)));
            let expected: Vec<_> = Field::iter()
                .map(|field| {
                    (
                        usize::from(u16::from(fields.field_bits(field))),
                        <&str>::from(field),
                    )
                })
                .collect();
            let names = fields
                .classifier(crate::fixtures::contract::QuietKit)
                .vocabulary();
            assert_eq!(
                crate::fixtures::contracts::walk().vocabulary().fields,
                names
            );
            assert_eq!(names.0.len(), expected.len());
            for (index, spelling) in expected {
                assert_eq!(
                    names.0.get(index).copied().map(<&str>::from),
                    Some(spelling)
                );
            }
            let label = <&str>::from(
                *names
                    .0
                    .get(code)
                    .expect("name code must be in the vocabulary"),
            );
            let status = if has_name { "found" } else { "missing" };
            Box::leak(format!("{label},{status}").into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
