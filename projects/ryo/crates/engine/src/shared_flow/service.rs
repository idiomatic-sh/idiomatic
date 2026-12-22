//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::interface::SharedFlowServicePort;
use super::interface::{Disposition, PolicyServicePort};
use crate::anchor_match::interface::AnchorMatchServicePort;
use crate::anchor_match::interface::AnchorSinkServicePort as _;
use crate::pack_compile::schema::{AnchorProgram, BoundCandidate};
use instrumentation::Instruments;
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use std::cell::OnceCell;

/// File-local execution services.
pub(super) struct SharedFlowService<W, P, A, I> {
    /// Registered grammar.
    worker: W,
    /// Pack policy.
    policy: P,
    /// File-local matcher factory.
    sessions: A,
    /// Caller measurements.
    instruments: I,
}
impl<W, P, A, I> SharedFlowService<W, P, A, I>
where
    I: Instruments,
{
    /// Construct one worker.
    pub(super) const fn new(worker: W, policy: P, sessions: A, instruments: I) -> Self {
        Self {
            worker,
            policy,
            sessions,
            instruments,
        }
    }
}
impl<W, P, A, I> SharedFlowServicePort for SharedFlowService<W, P, A, I>
where
    A: AnchorMatchServicePort,
    W: SyntaxStreamServicePort,
    P: PolicyServicePort,
    I: Instruments,
{
    type Policy = P;
    fn execute(
        &self,
        program: &AnchorProgram,
        source: ByteSlice<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        let mut sink = self.sessions.open(program, source);
        let demand = if program.leaves {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        };
        let status = W::Session::from((&self.worker, &mut sink)).visit(source, demand)?;
        if status != SyntaxAcceptance::Accepted {
            return Err(WalkError::Library);
        }
        let candidates = sink.finish()?;
        let mut published = Vec::new();
        let facts = OnceCell::new();
        for candidate in candidates {
            if let Some(request) = program
                .flows
                .get(candidate.rule)
                .ok_or(WalkError::Library)?
            {
                let _span = self.instruments.span(module_path!().into());
                let shared = facts.get_or_init(|| self.policy.prepare(source));
                if self.policy.decide(shared, request, candidate) == Disposition::Suppress {
                    continue;
                }
            }
            published.push(candidate);
        }
        let _publish = self
            .instruments
            .span(concat!(module_path!(), stringify!(.publish)).into());
        published.sort_by_key(|candidate| (candidate.rule, candidate.id));
        published.dedup();
        Ok(published)
    }
}
