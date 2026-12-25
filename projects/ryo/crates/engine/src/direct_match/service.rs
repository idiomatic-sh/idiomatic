//! Thin canonical direct-pull executor composing `direct_walk`, `matcher`, and `evaluator` statically.

use super::concepts::evaluator::interface::{EvaluatorServicePort, EvaluatorSessionServicePort as _};
use super::concepts::matcher::interface::MatcherServicePort;
use super::interface::DirectMatchServicePort;
use super::schema::{DirectHit, DirectProgram, DirectoryGate, ExecutionProfile};
use crate::direct_walk::concepts::file_walker::interface::FileWalkerServicePort;
use crate::direct_walk::schema::WalkAction;
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag, NameText, SyntaxAcceptance, TokenDemand};
use screening::WorkerScratch;
use visitor::DirectMatchVisitor;

mod screening;
mod trie_eval;
mod visitor;

pub(super) struct DirectMatchService<'a, P: SyntaxTreeProviderServicePort, Pol, W, M, E, I> {
    provider: &'a P,
    policy: &'a Pol,
    storage: P::Storage,
    walker: W,
    matcher: M,
    evaluator: E,
    instruments: I,
    scratch: WorkerScratch,
}

impl<'a, P, Pol, W, M, E, I> DirectMatchService<'a, P, Pol, W, M, E, I>
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    W: FileWalkerServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    pub(super) fn new(
        provider: &'a P,
        policy: &'a Pol,
        walker: W,
        matcher: M,
        evaluator: E,
        instruments: I,
    ) -> Self {
        Self {
            provider,
            policy,
            storage: provider.storage(),
            walker,
            matcher,
            evaluator,
            instruments,
            scratch: WorkerScratch::default(),
        }
    }

    fn run_file(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnose: Flag,
        diagnostics: &mut Vec<ByteSpan>,
        mut profile: Option<&mut ExecutionProfile>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if let Some(p) = profile.as_deref_mut() {
            p.files_seen.0 += 1;
        }
        let raw: &[u8] = source.into();
        let ok = self
            .instruments
            .measure(PointName::from(module_path!()), || {
                screening::screen_file(program, &self.evaluator, file, raw, &mut self.scratch)
            });
        if ok == Flag::Lowered && diagnose == Flag::Lowered {
            if let Some(p) = profile.as_deref_mut() {
                p.files_screened_out.0 += 1;
            }
            return Ok(Vec::new());
        }
        if let Some(p) = profile.as_deref_mut() {
            p.files_parsed.0 += 1;
        }
        let tok_d = if self.scratch.needs_tokens == Flag::Raised {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        };
        let flow_d = if self.scratch.needs_cfg == Flag::Raised {
            FlowDemand::Active
        } else {
            FlowDemand::Dormant
        };
        let mut results = Vec::new();
        let acceptance = {
            let mut consumer = DirectMatchConsumer {
                program,
                scratch: &mut self.scratch,
                file,
                source: raw,
                policy: self.policy,
                walker: &mut self.walker,
                matcher: &self.matcher,
                evaluator: &self.evaluator,
                instruments: &self.instruments,
                results: &mut results,
                diagnostics,
                diagnose,
                profile: profile.as_deref_mut(),
            };
            P::Session::from((self.provider, &mut consumer, &mut self.storage))
                .open_tree(file, source, tok_d, flow_d)?
        };
        match acceptance {
            SyntaxAcceptance::Rejected => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
            SyntaxAcceptance::Accepted => {
                if let Some(p) = profile {
                    for h in &results {
                        p.emitted_hits.0 += 1;
                        screening::bump_rule(&mut p.per_rule_emitted, h.rule, Count(1));
                    }
                }
                Ok(results)
            }
        }
    }
}

impl<
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    W: FileWalkerServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
> DirectMatchServicePort for DirectMatchService<'_, P, Pol, W, M, E, I>
{
    fn enter_directory(
        &self,
        program: &DirectProgram,
        dir: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        let DirectoryGate::Prefixes(ps) = &program.directory_gate else {
            return Ok(WalkAction::Descend);
        };
        let d = dir.0.trim_matches('/');
        if d.is_empty() {
            return Ok(WalkAction::Descend);
        }
        let ws = format!("{d}/");
        Ok(
            if ps
                .iter()
                .any(|p| p.starts_with(ws.as_str()) || ws.starts_with(p.as_ref()))
            {
                WalkAction::Descend
            } else {
                WalkAction::SkipSubtree
            },
        )
    }

    fn execute(
        &mut self,
        p: &DirectProgram,
        f: NameText<'_>,
        s: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.run_file(p, f, s, Flag::Lowered, &mut Vec::new(), None)
    }

    fn execute_profiled(
        &mut self,
        p: &DirectProgram,
        f: NameText<'_>,
        s: ByteSlice<'_>,
        prof: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.run_file(p, f, s, Flag::Lowered, &mut Vec::new(), Some(prof))
    }

    fn execute_diagnosed(
        &mut self,
        p: &DirectProgram,
        f: NameText<'_>,
        s: ByteSlice<'_>,
        d: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.run_file(p, f, s, Flag::Raised, d, None)
    }
}

struct DirectMatchConsumer<'a, Pol, W, M, E, I> {
    program: &'a DirectProgram,
    scratch: &'a mut WorkerScratch,
    file: NameText<'a>,
    source: &'a [u8],
    policy: &'a Pol,
    walker: &'a mut W,
    matcher: &'a M,
    evaluator: &'a E,
    instruments: &'a I,
    results: &'a mut Vec<DirectHit>,
    diagnostics: &'a mut Vec<ByteSpan>,
    diagnose: Flag,
    profile: Option<&'a mut ExecutionProfile>,
}

struct DirectMatchTreeReader<
    's,
    'a,
    Pol: PolicyServicePort,
    W: FileWalkerServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> {
    v: &'s mut DirectMatchConsumer<'a, Pol, W, M, E, I>,
    tree: &'s T,
}

impl<
    's,
    'a,
    Pol: PolicyServicePort,
    W: FileWalkerServicePort + 's,
    M: MatcherServicePort + 's,
    E: EvaluatorServicePort + 's,
    I: Instruments + 's,
    T: SyntaxTreeServicePort + 's,
> From<(&'s mut DirectMatchConsumer<'a, Pol, W, M, E, I>, &'s T)>
    for DirectMatchTreeReader<'s, 'a, Pol, W, M, E, I, T>
{
    fn from((v, tree): (&'s mut DirectMatchConsumer<'a, Pol, W, M, E, I>, &'s T)) -> Self {
        Self { v, tree }
    }
}

impl<
    'a,
    Pol: PolicyServicePort,
    W: FileWalkerServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
> TreeConsumerServicePort for DirectMatchConsumer<'a, Pol, W, M, E, I>
{
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, sp: ByteSpan) {
        self.diagnostics.push(sp);
    }
    type Walk<'s, T: SyntaxTreeServicePort + 's>
        = DirectMatchTreeReader<'s, 'a, Pol, W, M, E, I, T>
    where
        Self: 's;
}

impl<
    Pol: PolicyServicePort,
    W: FileWalkerServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> TreeWalkServicePort for DirectMatchTreeReader<'_, '_, Pol, W, M, E, I, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let token_plan =
            screening::prepare_active_tables(self.v.program, self.tree, self.v.scratch);
        let matcher_session = self.v.matcher.open(self.tree);
        let t_walk = self.v.profile.is_some().then(|| self.v.instruments.now_ns());
        let hits = if self.v.profile.is_some() {
            let mut visitor = DirectMatchVisitor::<_, _, _, true>::new(
                self.v.program,
                self.tree,
                self.v.source,
                self.v.scratch,
                matcher_session,
                self.v.instruments,
                token_plan,
                self.v.profile.as_deref_mut(),
            );
            self.v.walker.walk_preorder(self.tree, &mut visitor)?;
            visitor.hits
        } else {
            let mut visitor = DirectMatchVisitor::<_, _, _, false>::new(
                self.v.program,
                self.tree,
                self.v.source,
                self.v.scratch,
                matcher_session,
                self.v.instruments,
                token_plan,
                None,
            );
            self.v.walker.walk_preorder(self.tree, &mut visitor)?;
            visitor.hits
        };
        if let (Some(t0), Some(p)) = (t_walk, self.v.profile.as_deref_mut()) {
            p.walk.total_walk_ns += self.v.instruments.now_ns().saturating_sub(t0);
        }
        if self.v.diagnose == Flag::Raised {
            self.tree.semantic_diagnostics(self.v.diagnostics);
        }
        if !hits.is_empty() {
            *self.v.results = self.v.evaluator.open(self.tree, self.v.policy).evaluate(
                self.v.program,
                self.v.file,
                self.v.source,
                hits,
            )?;
        }
        Ok(())
    }
}
