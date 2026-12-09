//! Unit tests for regex-backed `source-matches` and `replace` typing.

use crate::cases::check_query;
use crate::typing::concepts::patterns::service::type_replace;
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::TypingAccess;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn type_replace_accepts_valid_regex_and_refuses_invalid_regex() {
    let ok = check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"a+\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut ok_state = new_typing_state(
        &ok,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    let Expression::Select(select) = &ok.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = type_select(&ok_state, &ok.linked.steps[0].name, select).expect("select");
    ok_state.steps.push(first);
    let Expression::Call(ok_call) = &ok.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let _typed = type_replace(&ok_state, &ok.linked.steps[1].name, ok_call).expect("valid replace");

    let bad = check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"[unclosed\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut bad_state = new_typing_state(
        &bad,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    let Expression::Select(bad_select) = &bad.linked.steps[0].expression else {
        panic!("expected select");
    };
    let bad_first = type_select(&bad_state, &bad.linked.steps[0].name, bad_select).expect("select");
    bad_state.steps.push(bad_first);
    let Expression::Call(bad_call) = &bad.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let _err =
        type_replace(&bad_state, &bad.linked.steps[1].name, bad_call).expect_err("invalid regex");
}
