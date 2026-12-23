//! Evaluate a correlated guard on original source coordinates.
use super::interface::GuardsServicePort;
use crate::anchor_match::schema::{FileCoordinates, GuardFailure, GuardTest};
use crate::pack_compile::{
    self, interface::PackCompileServicePort as _, schema::Capture, service_test,
};
use instrumentation::Off;
use ryo_language::NameText;
#[test]
fn distinguishes_columns_on_later_lines() {
    check(&super::factory::new(Off));
}
fn check(guards: &impl GuardsServicePort) {
    let plan = service_test::lower("match n: token word where n.column = 2; emit n;");
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("valid column");
    let file = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    for start in [2, 3] {
        let bindings = [Capture {
            field_index: 0_u32.into(),
            slot: 0_usize.into(),
            id: 0,
            start,
            end: start + 1,
        }];
        assert_eq!(
            guards.accepts(GuardTest {
                guard: &program.flows[0].early[0],
                bindings: &bindings,
                source: b"a\n b",
                file: &file,
                values: &[],
                maximum: Err(GuardFailure::Undefined)
            }),
            if start == 3 {
                Ok(())
            } else {
                Err(GuardFailure::Mismatch)
            }
        );
    }
}
