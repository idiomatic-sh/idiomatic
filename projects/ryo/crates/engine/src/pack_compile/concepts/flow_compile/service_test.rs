//! Directive grammar admission.
use super::interface::FlowCompileServicePort;
use crate::pack_compile::{
    schema::{AnchorProgram, ScheduleError},
    service_test,
};
use instrumentation::Off;

#[test]
fn missing_action_or_name_is_rejected_before_visiting() {
    check(&super::factory::new(&[], Off));
}
fn check(compiler: &impl FlowCompileServicePort) {
    for source in [
        r#"match x: root; emit x suppress comments(a,"(?P<same>s)","unknown");"#,
        r#"match x: root; emit x suppress comments(a,"unknown","(?P<name>.*)");"#,
        r#"match x: root; emit x suppress comments(a,"[","(?P<name>.*)");"#,
        r#"match x: root; emit x suppress comments(a,"^(?:(?P<same>s)|other)$","(?P<name>.*)");"#,
        r#"match x: root; emit x suppress comments(a,"(?P<next>n)?other","(?P<name>.*)");"#,
        r#"match x: root; emit x suppress comments(a,"(?P<disable>d)","(?P<name>a)|other");"#,
    ] {
        let plan = service_test::lower(source);
        assert_eq!(
            compiler.compile_flow(&mut AnchorProgram::default(), 0, &plan.first),
            Err(ScheduleError::InvalidExpression),
            "{source}"
        );
    }
}
