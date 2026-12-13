//! Tests for `RolesService`.

use super::interface::Roles as _;

use super::types::AstField;
use crate::cases::{Case, CaseName, Expect, Word, run};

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
    let code = u16::from(ryo_language::FieldCode::from(field));
    let name = <&'static str>::from(
        crate::fixtures::contracts::readers()
            .roles
            .field_name(field),
    );
    (code, name)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
