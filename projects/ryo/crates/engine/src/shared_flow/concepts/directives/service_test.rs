//! Stable source sweep across nested projected spans.
use super::interface::DirectivesServicePort;
use crate::pack_compile::schema::BoundCandidate;
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test};
use crate::shared_flow::schema::DirectiveBatch;
use instrumentation::Off;
#[test]
fn orders_all_bytes_of_nested_and_equal_offsets() {
    check(&super::factory::new(Off));
}
fn check(service: &impl DirectivesServicePort) {
    let plan = service_test::lower(
        r#"match x: root; emit x suppress comments(test,"(?P<same>skip)","(?P<name>.+)");"#,
    );
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("program");
    let mut rows = [65537_u32, 2, 16_777_216, 2, 255, 256, 0]
        .into_iter()
        .enumerate()
        .map(|(index, start)| {
            (
                BoundCandidate {
                    rule: index,
                    id: 0,
                    start,
                    end: start + 1,
                },
                0,
            )
        })
        .collect();
    let mut published = Vec::new();
    service
        .apply(DirectiveBatch {
            program: &program,
            source: b"",
            comments: &[],
            starts: &[0],
            rows: &mut rows,
            published: &mut published,
        })
        .expect("bounded offsets");
    assert_eq!(
        published.iter().map(|row| row.rule).collect::<Vec<_>>(),
        [6, 1, 3, 4, 5, 0, 2]
    );
}
