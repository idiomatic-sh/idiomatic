//! Unit proofs for `ScreenerService`.

use super::factory;
use super::interface::ScreenerServicePort;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::schema::SourceBytes;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};

struct PassPolicy;

impl PolicyServicePort for PassPolicy {
    type Facts = ();
    fn prepare(&self, _: ByteSlice<'_>, _: &[ScopedAnnotation], _: &mut Self::Facts) {}
    fn decide(&self, _: &Self::Facts, _: SuppressionRequest<'_>) -> Disposition {
        Disposition::Publish
    }
}

fn check(mut subject: impl ScreenerServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp.compile(&[], &[]).expect("empty program compiles");
    let admitted = subject.screen_file(&program, "sample.rs".into(), SourceBytes(b"fn main() {}"));
    assert_eq!(admitted, Flag::Lowered);
    let flags = subject.file_flags();
    assert_eq!(flags.needs_tokens, Flag::Lowered);
    assert_eq!(flags.needs_cfg, Flag::Lowered);
    assert!(subject.active_view().admitted.is_empty());
    assert_eq!(subject.mark_hit_rules(&program, &[]), Flag::Lowered);
}

#[test]
fn screener_rejects_empty_program_and_reports_flags() {
    let policy = PassPolicy;
    let reach = flow_reachability::factory::new(Off);
    let eval = evaluator::factory::new(&policy, reach, Off);
    check(factory::new(eval, Off));
}
