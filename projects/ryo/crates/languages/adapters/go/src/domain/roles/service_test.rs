//! Tests for `RolesService`.

use super::interface::{ClassifyRoles as _, Roles as _};
use super::service::RolesService;
use super::types::AstField;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Fillers as _;

type Input = AstField;
type Value = (u16, &'static str);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("none_role_is_code_zero"),
        word: Word::Succeeds,
        input: || AstField::None,
        expect: Expect::Value((0, "none")),
    },
    Case {
        name: CaseName("type_params_role_is_kebab_case"),
        word: Word::Succeeds,
        input: || AstField::TypeParams,
        expect: Expect::Value((70, "type-params")),
    },
    Case {
        name: CaseName("field_y_is_last_role"),
        word: Word::Succeeds,
        input: || AstField::FieldY,
        expect: Expect::Value((74, "y")),
    },
];

fn subject(field: Input) -> Value {
    let code = u16::from(RolesService.field_bits(field));
    let name = <&'static str>::from(RolesService.field_name(field));
    (code, name)
}

#[test]
fn succeeds() {
    let names = RolesService
        .classifier(crate::fixtures::contract::QuietKit)
        .vocabulary();
    assert_eq!(
        crate::fixtures::contracts::walk().vocabulary().fields,
        names
    );
    assert_eq!(names.0.len(), RolesService.fields().count());
    for field in RolesService.fields() {
        let code = usize::from(u16::from(RolesService.field_bits(field)));
        assert_eq!(
            names.0.get(code).copied(),
            Some(RolesService.field_name(field))
        );
    }
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
