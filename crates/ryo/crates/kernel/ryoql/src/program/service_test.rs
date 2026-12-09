//! Preserve the distinction between written names and linked identities.
use crate::{Expression, SourceReference, Syntax as _, cases::parser};
#[test]
fn source_names_keep_written_spelling_separate_from_definition_identity() {
    let parsed = parser()
        .read(crate::QueryView::from(
            "let rows = select * from \"function\"; let copy = select * from rows; emit copy subject file key(span);",
        ))
        .expect("the query parses");
    let first = crate::program::service::identity_of(parsed.steps[0].name.1)
        .expect("definition has identity");
    let second = crate::program::service::identity_of(parsed.steps[1].name.1)
        .expect("definition has identity");
    assert_ne!(first, second);
    assert_eq!(
        crate::program::service::spelling(&parsed.steps[0].name.0),
        "rows"
    );
    let Expression::Select(select) = &parsed.steps[1].expression else {
        panic!("the second step is a select");
    };
    let SourceReference::Step(reference) = &select.from.reference else {
        panic!("the second step reads the first step");
    };
    assert_eq!(crate::program::service::spelling(&reference.0), "rows");
    assert_eq!(
        crate::program::service::identity_of(reference.1),
        Some(first)
    );
    assert_eq!(
        crate::program::service::identity_of(parsed.emit.step.1),
        Some(second)
    );
}
