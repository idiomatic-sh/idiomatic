//! Thin canonical direct-pull executor composing isolated profiled concept ports statically.

use super::interface::DirectMatchServicePort;
use super::schema::{
    DirectHit, DirectProgram, DirectoryGate, ExecutionProfile, FileContext, FileScreenFlags,
    SourceBytes,
};
use crate::direct_walk::schema::WalkAction;
use crate::walk_runner::interface::WalkRunnerServicePort;
use crate::walk_runner::types::{DiagnosticTarget, WalkProfile, WalkRunInput};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{ByteSpan, Count, Flag, NameText, SyntaxAcceptance, TokenDemand};
use std::ops::AddAssign;

/// Derived parser demand flags for opening one syntax tree.
struct FileDemands {
    tokens: TokenDemand,
    flow: FlowDemand,
}

const fn file_demands(flags: FileScreenFlags) -> FileDemands {
    let tokens = match flags.needs_tokens {
        Flag::Raised => TokenDemand::WithTokens,
        Flag::Lowered => TokenDemand::NodesOnly,
    };
    let flow = match flags.needs_cfg {
        Flag::Raised => FlowDemand::Active,
        Flag::Lowered => FlowDemand::Dormant,
    };
    FileDemands { tokens, flow }
}

fn finalize_acceptance(
    acceptance: SyntaxAcceptance,
    results: Vec<DirectHit>,
    mut profile: WalkProfile<'_>,
) -> Result<Vec<DirectHit>, WalkError> {
    match acceptance {
        SyntaxAcceptance::Rejected if results.is_empty() => Err(WalkError::Rejected),
        SyntaxAcceptance::Undetermined => Err(WalkError::Library),
        SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected => {
            if let WalkProfile::Profiled(prof) = &mut profile {
                for h in &results {
                    prof.emitted_hits.0 += 1;
                    if prof.per_rule_emitted.len() <= h.rule.0 {
                        prof.per_rule_emitted.resize(h.rule.0 + 1, Count(0));
                    }
                    if let Some(slot) = prof.per_rule_emitted.get_mut(h.rule.0) {
                        slot.0 += 1;
                    }
                }
            }
            Ok(results)
        }
    }
}

pub(super) struct DirectMatchService<'a, P: SyntaxTreeProviderServicePort, R, I> {
    provider: &'a P,
    storage: P::Storage,
    runner: R,
    instruments: I,
}

impl<'a, P, R, I> DirectMatchService<'a, P, R, I>
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    pub(super) fn new(provider: &'a P, runner: R, instruments: I) -> Self {
        Self {
            provider,
            storage: provider.storage(),
            runner,
            instruments,
        }
    }
}

impl<P: SyntaxTreeProviderServicePort, R: WalkRunnerServicePort, I: Instruments>
    DirectMatchServicePort for DirectMatchService<'_, P, R, I>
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
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let raw: &[u8] = source.into();
        let ok = self
            .instruments
            .measure(PointName::from(module_path!()), || {
                self.runner.screen_file(program, file, SourceBytes(raw))
            });
        if ok == Flag::Lowered {
            return Ok(Vec::new());
        }
        let demands = file_demands(self.runner.file_flags());
        let mut results = Vec::new();
        let acceptance = {
            let mut consumer = R::Consumer::from((
                &mut self.runner,
                WalkRunInput {
                    program,
                    file,
                    source: SourceBytes(raw),
                    results: &mut results,
                    profile: WalkProfile::Quiet,
                    diagnostics: DiagnosticTarget::Ignore,
                },
            ));
            P::Session::from((self.provider, &mut consumer, &mut self.storage)).open_tree(
                file.path,
                source,
                demands.tokens,
                demands.flow,
            )?
        };
        if acceptance == SyntaxAcceptance::Rejected {
            results = self.runner.run_rejected(program, file, SourceBytes(raw))?;
        }
        finalize_acceptance(acceptance, results, WalkProfile::Quiet)
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        profile.files_seen.0 += 1;
        let raw: &[u8] = source.into();
        let ok = self
            .instruments
            .measure(PointName::from(module_path!()), || {
                self.runner.screen_file(program, file, SourceBytes(raw))
            });
        if ok == Flag::Lowered {
            profile.files_screened_out.0 += 1;
            return Ok(Vec::new());
        }
        profile.files_parsed.0 += 1;
        let demands = file_demands(self.runner.file_flags());
        let mut results = Vec::new();
        let acceptance = {
            let mut consumer = R::Consumer::from((
                &mut self.runner,
                WalkRunInput {
                    program,
                    file,
                    source: SourceBytes(raw),
                    results: &mut results,
                    profile: WalkProfile::Profiled(profile),
                    diagnostics: DiagnosticTarget::Ignore,
                },
            ));
            P::Session::from((self.provider, &mut consumer, &mut self.storage)).open_tree(
                file.path,
                source,
                demands.tokens,
                demands.flow,
            )?
        };
        if acceptance == SyntaxAcceptance::Rejected {
            results = self.runner.run_rejected(program, file, SourceBytes(raw))?;
        }
        finalize_acceptance(acceptance, results, WalkProfile::Profiled(profile))
    }

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let raw: &[u8] = source.into();
        let screened = self
            .instruments
            .measure(PointName::from(module_path!()), || {
                self.runner.screen_file(program, file, SourceBytes(raw))
            });
        let demands = match screened {
            Flag::Raised | Flag::Lowered => file_demands(self.runner.file_flags()),
        };
        let mut results = Vec::new();
        let acceptance = {
            let mut consumer = R::Consumer::from((
                &mut self.runner,
                WalkRunInput {
                    program,
                    file,
                    source: SourceBytes(raw),
                    results: &mut results,
                    profile: WalkProfile::Quiet,
                    diagnostics: DiagnosticTarget::Collect(diagnostics),
                },
            ));
            P::Session::from((self.provider, &mut consumer, &mut self.storage)).open_tree(
                file.path,
                source,
                demands.tokens,
                demands.flow,
            )?
        };
        if acceptance == SyntaxAcceptance::Rejected {
            results.clear();
            if screened == Flag::Raised {
                results = self.runner.run_rejected(program, file, SourceBytes(raw))?;
            }
        }
        finalize_acceptance(acceptance, results, WalkProfile::Quiet)
    }
}

impl AddAssign<&Self> for ExecutionProfile {
    fn add_assign(&mut self, other: &Self) {
        self.files_seen.0 += other.files_seen.0;
        self.files_screened_out.0 += other.files_screened_out.0;
        self.files_parsed.0 += other.files_parsed.0;
        self.nodes_visited.0 += other.nodes_visited.0;
        self.anchor_dispatches.0 += other.anchor_dispatches.0;
        self.structural_hits.0 += other.structural_hits.0;
        self.emitted_hits.0 += other.emitted_hits.0;
        self.walk.total_walk_ns += other.walk.total_walk_ns;
        self.walk.visitor_ns += other.walk.visitor_ns;
        self.walk.preload_ns += other.walk.preload_ns;
        self.walk.hot_gate_ns += other.walk.hot_gate_ns;
        self.walk.match_root_ns += other.walk.match_root_ns;
        self.walk.token_root_ns += other.walk.token_root_ns;
        self.walk.matcher.local_ns += other.walk.matcher.local_ns;
        self.walk.matcher.child_ns += other.walk.matcher.child_ns;
        self.walk.matcher.desc_ns += other.walk.matcher.desc_ns;
        self.walk.matcher.anc_ns += other.walk.matcher.anc_ns;
        self.walk.matcher.sib_ns += other.walk.matcher.sib_ns;
        self.walk.matcher.keyed_sib_ns += other.walk.matcher.keyed_sib_ns;
        for (dst, src) in [
            (&mut self.per_rule_dispatches, &other.per_rule_dispatches),
            (&mut self.per_rule_hits, &other.per_rule_hits),
            (&mut self.per_rule_emitted, &other.per_rule_emitted),
            (&mut self.per_clause_dispatches, &other.per_clause_dispatches),
            (&mut self.per_clause_hits, &other.per_clause_hits),
            (&mut self.per_kind_nodes, &other.per_kind_nodes),
            (&mut self.per_kind_fast_gate, &other.per_kind_fast_gate),
            (&mut self.per_kind_dispatches, &other.per_kind_dispatches),
        ] {
            if dst.len() < src.len() {
                dst.resize(src.len(), Count(0));
            }
            for (d, s) in dst.iter_mut().zip(src) {
                d.0 += s.0;
            }
        }
        for (dst, src) in [
            (&mut self.per_rule_ns, &other.per_rule_ns),
            (&mut self.per_clause_ns, &other.per_clause_ns),
            (&mut self.per_kind_gate_ns, &other.per_kind_gate_ns),
            (&mut self.per_kind_match_ns, &other.per_kind_match_ns),
        ] {
            if dst.len() < src.len() {
                dst.resize(src.len(), 0);
            }
            for (d, s) in dst.iter_mut().zip(src) {
                *d += *s;
            }
        }
    }
}
