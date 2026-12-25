//! Factory for the canonical direct-pull executor.

use super::concepts::evaluator::interface::EvaluatorServicePort;
use super::concepts::matcher::interface::MatcherServicePort;
use super::interface::DirectMatchServicePort;
use super::service::DirectMatchService;
use crate::direct_walk::concepts::file_walker;
use crate::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use crate::direct_walk::schema::{ChildPreload, FileSelection, WalkAction};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{KindBits, NameText};

struct NullWalkVisitor;

struct NullNodeVisitor;

impl<'a, T: SyntaxTreeServicePort + 'a> From<(&'a mut NullWalkVisitor, &'a T)> for NullNodeVisitor {
    fn from(_: (&'a mut NullWalkVisitor, &'a T)) -> Self {
        Self
    }
}

impl<Node: Copy + Eq> NodeVisitorServicePort<Node> for NullNodeVisitor {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }

    fn visit(&mut self, _step: VisitStep<'_, Node>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::SkipSubtree)
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl WalkVisitorServicePort for NullWalkVisitor {
    fn enter_directory(&mut self, _directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Skip)
    }

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = NullNodeVisitor
    where
        Self: 'a;
}

/// Construct a measured `DirectMatchServicePort` with all collaborators injected at the edge.
pub fn new<'a, P, Pol, M, E, I>(
    provider: &'a P,
    policy: &'a Pol,
    matcher: M,
    evaluator: E,
    instruments: I,
) -> impl DirectMatchServicePort + 'a
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    M: MatcherServicePort + 'a,
    E: EvaluatorServicePort + 'a,
    I: Instruments + Clone + 'a,
{
    let walker = file_walker::factory::new(NullWalkVisitor, instruments.clone());
    DirectMatchService::new(provider, policy, walker, matcher, evaluator, instruments)
}
