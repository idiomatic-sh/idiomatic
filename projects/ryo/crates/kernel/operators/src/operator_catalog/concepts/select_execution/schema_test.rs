//! Candidate terms expose only the ordered prefix before a possible worker fault.
use super::schema::CandidateTerms;
use crate::compare::types::{Function, Scalar};
use crate::scalar_selection::service_test::Remap;
use ryo_table::table::types::CellKind;
use std::ptr;

#[test]
fn candidate_terms_stop_before_a_nested_remapped_pattern() {
    let column = || Scalar::Column(0.into(), 1.into(), CellKind::Symbol);
    let call = Scalar::Call(Function::StartsWith, vec![column(), column()]);
    let flag = || Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Flag));
    let condition = Scalar::And(
        flag(),
        Box::new(Scalar::And(Box::new(Scalar::Not(Box::new(call))), flag())),
    );
    let pure = Remap(Function::StartsWith, Function::EndsWith);
    let pattern = Remap(Function::StartsWith, Function::Matches);
    let all = CandidateTerms::from((&condition, &pure));
    let prefix = CandidateTerms::from((&condition, &pattern));
    assert_eq!(all.as_ref().len(), 3);
    let [first] = prefix.as_ref() else {
        panic!("only the leading flag is safe to probe");
    };
    assert!(ptr::eq(*first, all.as_ref()[0]));
}
