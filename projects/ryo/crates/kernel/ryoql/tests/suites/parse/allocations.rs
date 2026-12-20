//! Cloning a retained batch must not allocate a second copy of its parsed data.
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RuleText;

#[test]
fn retained_program_shares_its_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::retained_program_shares_its_storage"
    )) {
        return;
    }
    let parser = ryo_ryoql::factory::new(crate::support::syntax::factory::reader(Off), Off);
    let source = RuleText::Written(
        include_str!("../../fixtures/check/django/rule.ryoql")
            .to_owned()
            .into(),
    );
    let results = parser.rules(&[&source]);
    let [RuleProgram::Parsed(root)] = results.0.as_slice() else {
        panic!("expected one parsed rule");
    };
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let other = std::hint::black_box(root.clone());
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(std::ptr::eq(root.as_ref(), other.as_ref()));
}
