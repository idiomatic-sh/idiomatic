//! Structural admission is closed over both provider vocabularies.
use super::interface::PatternPlanServicePort;
use super::types::{CaptureMode, Navigation, PatternFault, Seal};
use crate::cases;
use instrumentation::Off;
use ryo_relations::description::types::{FieldWord, KindWord};

#[test]
fn resolves_fields_and_binds_scoped_counts() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    check(&planner);
}
fn check(planner: &impl PatternPlanServicePort) {
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["root", "list", "item", "plus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "items", "member"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let lower = |source| planner.lower(source, &vocabulary, 3_usize.into());
    let plan = lower("match x: root { items: list { count(member: item) > 7 } }; emit x;".into())
        .expect("bound plan");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    let edge = &plan.first.root.edges[0];
    assert_eq!(edge.navigation, Navigation::Field(1_u16.into()));
    assert_eq!(edge.target.edges[0].seal, Seal::MoreThan(7_usize.into()));
    assert!(matches!(
        lower("match x: root { bogus: item }; emit x;".into()),
        Err(PatternFault::Field(_))
    ));
    assert!(matches!(
        lower("match x: root; emit x suppress unknown(test);".into()),
        Err(PatternFault::Suppression(_))
    ));
    for bad in [
        "match x: absent; emit x;",
        "match x: root; emit y;",
        "pattern loop = @loop; match x: @loop; emit x;",
        "match x: token root; emit x;",
        "match x: root {not exists has y: item}; emit y;",
    ] {
        assert!(
            matches!(
                lower(bad.into()),
                Err(PatternFault::Kind(_)
                    | PatternFault::Definition(_)
                    | PatternFault::Binding(_)
                    | PatternFault::Element)
            ),
            "{bad}"
        );
    }
}
