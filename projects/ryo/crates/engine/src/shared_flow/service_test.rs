//! Token demand and lazy policy execution.
use super::interface::SharedFlowServicePort;
use super::interface::{Disposition, PolicyServicePort};
use crate::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorProgram, BoundCandidate},
    service_test::lower,
};
use instrumentation::Off;
use ryo_language::walk::concepts::{
    syntax_session::interface::SyntaxSessionServicePort,
    syntax_stream::interface::SyntaxStreamServicePort,
    syntax_visit::{interface::SyntaxVisitServicePort, schema::SyntaxNode},
};
use ryo_language::{
    SyntaxAcceptance, TokenDemand,
    author::types::ByteSlice,
    connection::{concepts::vocabulary::types::WalkVocabulary, errors::WalkError},
};
use ryo_plan::pattern_plan::types::PolicyRequest;
use std::cell::Cell;

struct Grammar;
struct Session<'a, S>(&'a mut S);
impl<'a, S> From<(&'a Grammar, &'a mut S)> for Session<'a, S> {
    fn from((_, sink): (&'a Grammar, &'a mut S)) -> Self {
        Self(sink)
    }
}
impl SyntaxStreamServicePort for Grammar {
    type Session<'a, S: SyntaxVisitServicePort + 'a> = Session<'a, S>;
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}
impl<S: SyntaxVisitServicePort> SyntaxSessionServicePort for Session<'_, S> {
    fn visit(
        &mut self,
        _source: ByteSlice<'_>,
        demand: TokenDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        assert_eq!(demand, TokenDemand::WithTokens);
        self.0.enter(SyntaxNode {
            id: 0,
            kind: 5,
            tag: 0,
            field: 0,
            ordinal: 0,
            start: 0,
        });
        self.0.leave(1);
        Ok(SyntaxAcceptance::Accepted)
    }
}

struct Policy<'a>(&'a Cell<usize>);
impl PolicyServicePort for Policy<'_> {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>) -> usize {
        self.0.set(self.0.get() + 1);
        <&[u8]>::from(source).len()
    }
    fn decide(&self, facts: &usize, request: &PolicyRequest, _hit: BoundCandidate) -> Disposition {
        assert_eq!(*facts, 1);
        assert_eq!(request.name.as_ref(), "filter");
        if request.argument.as_ref() == "omit" {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

#[test]
fn computes_policy_facts_only_once_for_surviving_captures() {
    let plans = [
        "match n: token word where n.text = a; emit n suppress filter(omit);",
        "match n: token word where n.text = a; emit n suppress filter(keep);",
    ]
    .map(lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let worker = super::factory::new(
        Grammar,
        Policy(&calls),
        crate::anchor_match::factory::new(Off),
        Off,
    );
    check(&worker, &program, &calls);
}
fn check(worker: &impl SharedFlowServicePort, program: &AnchorProgram, calls: &Cell<usize>) {
    assert_eq!(
        worker
            .execute(program, b"b".as_slice().into())
            .expect("visit"),
        []
    );
    assert_eq!(calls.get(), 0);
    let hits = worker
        .execute(program, b"a".as_slice().into())
        .expect("visit");
    assert_eq!(
        hits,
        [BoundCandidate {
            rule: 1,
            id: 0,
            start: 0,
            end: 1
        }]
    );
    assert_eq!(calls.get(), 1);
}
