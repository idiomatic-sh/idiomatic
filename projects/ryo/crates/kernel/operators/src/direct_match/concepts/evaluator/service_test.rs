//! Unit proofs for `EvaluatorService`.

use super::factory;
use super::interface::EvaluatorServicePort;
use crate::direct_match::concepts::flow_reachability;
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

fn check(subject: &impl EvaluatorServicePort) {
    assert_eq!(
        subject.file_guards_hold(&[], &[], "src/lib.rs".into()),
        Flag::Raised
    );
}

#[test]
fn evaluator_accepts_empty_file_guards() {
    let policy = PassPolicy;
    let reach = flow_reachability::factory::new(Off);
    let subject = factory::new(&policy, reach, Off);
    check(&subject);
}
