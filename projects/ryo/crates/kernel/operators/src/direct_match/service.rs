//! Thin canonical direct-pull executor composing isolated profiled concept ports statically.

use super::interface::DirectMatchServicePort;
use super::schema::internal::DirectoryGate;
use super::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    ProfileSink, SourceBytes,
};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_walk::schema::WalkAction;
use crate::walk_runner::interface::WalkRunnerServicePort;
use crate::walk_runner::types::{ExtractTarget, MatchTarget, WalkProfile, WalkRunInput};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{ByteSpan, Count, Flag, NameText, SyntaxAcceptance};
use std::ops::AddAssign;

/// Maximum retained capacity of `last_diagnostics` across files on a worker.
const LAST_DIAGNOSTICS_RETAIN_CAP: usize = 64;

/// Borrowed mutable `Count` counter vector supporting element-wise accumulation.
struct CountVecMut<'a>(&'a mut Vec<Count>);

impl CountVecMut<'_> {
    /// Merge per-counter `Count` values element-wise.
    fn add_assign_slice(&mut self, src: &[Count]) {
        if self.0.len() < src.len() {
            self.0.resize(src.len(), Count(0));
        }
        for (dst_item, src_item) in self.0.iter_mut().zip(src) {
            dst_item.0 += src_item.0;
        }
    }
}

/// Borrowed mutable `u64` nanosecond vector supporting element-wise accumulation.
struct U64VecMut<'a>(&'a mut Vec<u64>);

impl U64VecMut<'_> {
    /// Merge per-counter nanosecond values element-wise.
    fn add_assign_slice(&mut self, src: &[u64]) {
        if self.0.len() < src.len() {
            self.0.resize(src.len(), 0);
        }
        for (dst_item, src_item) in self.0.iter_mut().zip(src) {
            *dst_item += *src_item;
        }
    }
}

/// Bundled request inputs for one canonical single-session file execution.
struct CanonicalFileRequest<'a> {
    /// Optional compiled ordinary match program.
    match_prog: MatchProgramSlot<'a>,
    /// Optional compiled Stage-1 extraction program.
    extract: ExtractPlan<'a>,
    /// File path and host metadata.
    file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    source: ByteSlice<'a>,
    /// Optional caller profiling sink.
    profile: WalkProfile<'a>,
}

/// Pre-parse screening outcome for a single canonical file execution.
#[derive(Clone, Copy)]
struct FileAdmission {
    /// Whether ordinary matching was admitted.
    match_admitted: Flag,
    /// Whether extraction was admitted.
    extract_admitted: Flag,
}

/// Optional ordinary match program passed into the single canonical file execution pipeline.
#[derive(Clone, Copy)]
enum MatchProgramSlot<'a> {
    /// Extraction-only execution (no ordinary match program).
    None,
    /// Ordinary matching active against this compiled program.
    Active(&'a DirectProgram),
}

/// Direct-pull execution service wiring a syntax-tree provider, walk runner, and instrumentation.
pub(super) struct DirectMatchService<'a, P: SyntaxTreeProviderServicePort, R, I> {
    /// Syntax-tree provider opening native trees for admitted files.
    provider: &'a P,
    /// Reusable provider storage owned per worker.
    storage: P::Storage,
    /// Walk runner executing screening, tree walks, and evaluation.
    runner: R,
    /// Performance instrumentation recorder.
    instruments: I,
    /// Collected syntax/semantic diagnostics from the most recent canonical file execution.
    last_diagnostics: Vec<ByteSpan>,
}

impl<'a, P, R, I> DirectMatchService<'a, P, R, I>
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    /// Construct a new direct-match service bound to `provider`, `runner`, and `instruments`.
    pub(super) fn new(provider: &'a P, runner: R, instruments: I) -> Self {
        Self {
            provider,
            storage: provider.storage(),
            runner,
            instruments,
            last_diagnostics: Vec::new(),
        }
    }

    /// Clear `last_diagnostics` while capping retained capacity to bound worker RSS.
    fn reset_last_diagnostics(&mut self) {
        self.last_diagnostics.clear();
        if self.last_diagnostics.capacity() > LAST_DIAGNOSTICS_RETAIN_CAP {
            self.last_diagnostics.shrink_to(LAST_DIAGNOSTICS_RETAIN_CAP);
        }
    }

    /// Screen active match and extract programs before opening a native syntax tree.
    fn screen_canonical_file(
        &mut self,
        match_prog: MatchProgramSlot<'_>,
        extract: ExtractPlan<'_>,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> FileAdmission {
        let mut match_admitted = Flag::Lowered;
        if let MatchProgramSlot::Active(program) = match_prog {
            match_admitted = self
                .instruments
                .measure(PointName::from(module_path!()), || {
                    self.runner.screen_file(program, file, src)
                });
        }
        let mut extract_admitted = Flag::Lowered;
        if let ExtractPlan::Extract(ext) = extract
            && ext.is_empty() == Flag::Lowered
        {
            extract_admitted = self
                .instruments
                .measure(PointName::from(module_path!()), || {
                    self.runner.screen_file(&ext.direct, file, src)
                });
        }
        FileAdmission {
            match_admitted,
            extract_admitted,
        }
    }

    /// Execute ONE canonical pipeline for a file after screening, returning early if screened out
    /// and no extraction program is active.
    fn run_screened_canonical_file(
        &mut self,
        mut req: CanonicalFileRequest<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let WalkProfile::Profiled(prof) = &mut req.profile {
            prof.files_seen.0 += 1;
        }
        let raw: &[u8] = req.source.into();
        let src = SourceBytes(raw);
        let admission = self.screen_canonical_file(req.match_prog, req.extract, req.file, src);
        let extract_active = match req.extract {
            ExtractPlan::None => Flag::Lowered,
            ExtractPlan::Extract(ext) => {
                if ext.is_empty() == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        };
        if admission.match_admitted == Flag::Lowered
            && admission.extract_admitted == Flag::Lowered
            && extract_active == Flag::Lowered
        {
            if let WalkProfile::Profiled(prof) = &mut req.profile {
                prof.files_screened_out.0 += 1;
            }
            self.reset_last_diagnostics();
            return Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Accepted,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            });
        }
        self.open_and_run_canonical_file(req, src, admission, rows_out)
    }

    /// Execute ONE canonical pipeline unconditionally opening the native syntax tree for diagnostics.
    fn run_diagnosed_canonical_file(
        &mut self,
        mut req: CanonicalFileRequest<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let WalkProfile::Profiled(prof) = &mut req.profile {
            prof.files_seen.0 += 1;
        }
        let raw: &[u8] = req.source.into();
        let src = SourceBytes(raw);
        let admission = self.screen_canonical_file(req.match_prog, req.extract, req.file, src);
        self.open_and_run_canonical_file(req, src, admission, rows_out)
    }

    /// Open ONE provider session running matching, optional extraction, exclusions, and diagnostics,
    /// retaining only syntax-independent findings when `SyntaxAcceptance::Rejected`.
    fn open_and_run_canonical_file(
        &mut self,
        mut req: CanonicalFileRequest<'_>,
        src: SourceBytes<'_>,
        admission: FileAdmission,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let WalkProfile::Profiled(prof) = &mut req.profile {
            prof.files_parsed.0 += 1;
        }
        let before_rows = rows_out.len();
        let mut hits = Vec::new();
        let mut diagnostics = Vec::new();
        let open_result = {
            let match_target = match (req.match_prog, admission.match_admitted) {
                (MatchProgramSlot::Active(program), Flag::Raised) => MatchTarget::Collect {
                    program,
                    results: &mut hits,
                },
                _ => MatchTarget::None,
            };
            let extract_target = match (req.extract, admission.extract_admitted) {
                (ExtractPlan::Extract(ext), Flag::Raised) => ExtractTarget::Collect {
                    program: ext,
                    rows: rows_out,
                },
                _ => ExtractTarget::None,
            };
            let mut consumer = R::Consumer::from((
                &mut self.runner,
                WalkRunInput {
                    match_target,
                    extract: extract_target,
                    file: req.file,
                    source: src,
                    profile: match &mut req.profile {
                        WalkProfile::Quiet => WalkProfile::Quiet,
                        WalkProfile::Profiled(prof) => WalkProfile::Profiled(prof),
                    },
                    diagnostics: &mut diagnostics,
                },
            ));
            P::Session::from((self.provider, &mut consumer, &mut self.storage))
                .open_tree(req.file.path, req.source)
        };
        let acceptance = match open_result {
            Ok(acc) => acc,
            Err(WalkError::Rejected) => SyntaxAcceptance::Rejected,
            Err(err) => {
                self.last_diagnostics.clear();
                if self.last_diagnostics.capacity() > LAST_DIAGNOSTICS_RETAIN_CAP {
                    self.last_diagnostics.shrink_to(LAST_DIAGNOSTICS_RETAIN_CAP);
                }
                self.last_diagnostics.extend_from_slice(&diagnostics);
                return Err(err);
            }
        };
        if acceptance == SyntaxAcceptance::Rejected {
            rows_out.truncate(before_rows);
            match req.match_prog {
                MatchProgramSlot::Active(program) => {
                    hits.retain(|hit| {
                        program.body.is_rule_syntax_independent(hit.rule) == Flag::Raised
                    });
                }
                MatchProgramSlot::None => hits.clear(),
            }
        }
        self.last_diagnostics.clear();
        if self.last_diagnostics.capacity() > LAST_DIAGNOSTICS_RETAIN_CAP {
            self.last_diagnostics.shrink_to(LAST_DIAGNOSTICS_RETAIN_CAP);
        }
        self.last_diagnostics.extend_from_slice(&diagnostics);
        if acceptance == SyntaxAcceptance::Undetermined {
            return Err(WalkError::Library);
        }
        if let WalkProfile::Profiled(prof) = &mut req.profile {
            for hit in &hits {
                prof.emitted_hits.0 += 1;
                if prof.per_rule_emitted.len() <= hit.rule.0 {
                    prof.per_rule_emitted.resize(hit.rule.0 + 1, Count(0));
                }
                if let Some(slot) = prof.per_rule_emitted.get_mut(hit.rule.0) {
                    slot.0 += 1;
                }
            }
        }
        Ok(FileExecutionOutcome {
            acceptance,
            hits,
            diagnostics,
        })
    }
}

impl<P: SyntaxTreeProviderServicePort, R: WalkRunnerServicePort, I: Instruments>
    DirectMatchServicePort for DirectMatchService<'_, P, R, I>
{
    fn enter_directory(
        &self,
        program: &DirectProgram,
        directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        let DirectoryGate::Prefixes(prefixes) = &program.body.directory_gate else {
            return Ok(WalkAction::Descend);
        };
        let trimmed = directory.0.trim_matches('/');
        if trimmed.is_empty() {
            return Ok(WalkAction::Descend);
        }
        Ok(
            if prefixes.iter().any(|prefix| {
                prefix
                    .strip_prefix(trimmed)
                    .is_some_and(|rest| rest.starts_with('/'))
                    || trimmed.starts_with(prefix.as_ref())
            }) {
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
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut unused_rows = Vec::new();
        let outcome = self.run_screened_canonical_file(
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract: ExtractPlan::None,
                file,
                source,
                profile: WalkProfile::Quiet,
            },
            &mut unused_rows,
        );
        self.instruments.leave(start, &[]);
        let outcome = outcome?;
        match outcome.acceptance {
            SyntaxAcceptance::Rejected if outcome.hits.is_empty() => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
            SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected => Ok(outcome.hits),
        }
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let mut unused_rows = Vec::new();
        let outcome = self.run_screened_canonical_file(
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract: ExtractPlan::None,
                file,
                source,
                profile: WalkProfile::Profiled(profile),
            },
            &mut unused_rows,
        )?;
        match outcome.acceptance {
            SyntaxAcceptance::Rejected if outcome.hits.is_empty() => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
            SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected => Ok(outcome.hits),
        }
    }

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let mut unused_rows = Vec::new();
        let outcome = self.run_diagnosed_canonical_file(
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract: ExtractPlan::None,
                file,
                source,
                profile: WalkProfile::Quiet,
            },
            &mut unused_rows,
        )?;
        diagnostics.extend_from_slice(&outcome.diagnostics);
        match outcome.acceptance {
            SyntaxAcceptance::Rejected if outcome.hits.is_empty() => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
            SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected => Ok(outcome.hits),
        }
    }

    fn extract_rows(
        &mut self,
        program: &ExtractProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if program.is_empty() == Flag::Raised {
            return Ok(());
        }
        let outcome = self.run_screened_canonical_file(
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::None,
                extract: ExtractPlan::Extract(program),
                file,
                source,
                profile: WalkProfile::Quiet,
            },
            out,
        )?;
        match outcome.acceptance {
            SyntaxAcceptance::Accepted => Ok(()),
            SyntaxAcceptance::Rejected => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
        }
    }

    fn execute_and_extract(
        &mut self,
        program: &DirectProgram,
        extract: ExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: ProfileSink<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let walk_profile = match profile {
            ProfileSink::Quiet => WalkProfile::Quiet,
            ProfileSink::Profiled(prof) => WalkProfile::Profiled(prof),
        };
        self.run_screened_canonical_file(
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract,
                file,
                source,
                profile: walk_profile,
            },
            rows_out,
        )
    }
}

impl AddAssign<&Self> for ExecutionProfile {
    fn add_assign(&mut self, rhs: &Self) {
        self.files_seen.0 += rhs.files_seen.0;
        self.files_screened_out.0 += rhs.files_screened_out.0;
        self.files_parsed.0 += rhs.files_parsed.0;
        self.nodes_visited.0 += rhs.nodes_visited.0;
        self.anchor_dispatches.0 += rhs.anchor_dispatches.0;
        self.structural_hits.0 += rhs.structural_hits.0;
        self.emitted_hits.0 += rhs.emitted_hits.0;
        self.walk.total_walk_ns += rhs.walk.total_walk_ns;
        self.walk.visitor_ns += rhs.walk.visitor_ns;
        self.walk.preload_ns += rhs.walk.preload_ns;
        self.walk.hot_gate_ns += rhs.walk.hot_gate_ns;
        self.walk.match_root_ns += rhs.walk.match_root_ns;
        self.walk.token_root_ns += rhs.walk.token_root_ns;
        self.walk.matcher.local_ns += rhs.walk.matcher.local_ns;
        self.walk.matcher.child_ns += rhs.walk.matcher.child_ns;
        self.walk.matcher.desc_ns += rhs.walk.matcher.desc_ns;
        self.walk.matcher.anc_ns += rhs.walk.matcher.anc_ns;
        self.walk.matcher.sib_ns += rhs.walk.matcher.sib_ns;
        self.walk.matcher.keyed_sib_ns += rhs.walk.matcher.keyed_sib_ns;
        CountVecMut(&mut self.per_rule_dispatches).add_assign_slice(&rhs.per_rule_dispatches);
        CountVecMut(&mut self.per_rule_hits).add_assign_slice(&rhs.per_rule_hits);
        CountVecMut(&mut self.per_rule_emitted).add_assign_slice(&rhs.per_rule_emitted);
        CountVecMut(&mut self.per_clause_dispatches).add_assign_slice(&rhs.per_clause_dispatches);
        CountVecMut(&mut self.per_clause_hits).add_assign_slice(&rhs.per_clause_hits);
        CountVecMut(&mut self.per_kind_nodes).add_assign_slice(&rhs.per_kind_nodes);
        CountVecMut(&mut self.per_kind_fast_gate).add_assign_slice(&rhs.per_kind_fast_gate);
        CountVecMut(&mut self.per_kind_dispatches).add_assign_slice(&rhs.per_kind_dispatches);
        U64VecMut(&mut self.per_rule_ns).add_assign_slice(&rhs.per_rule_ns);
        U64VecMut(&mut self.per_clause_ns).add_assign_slice(&rhs.per_clause_ns);
        U64VecMut(&mut self.per_kind_gate_ns).add_assign_slice(&rhs.per_kind_gate_ns);
        U64VecMut(&mut self.per_kind_match_ns).add_assign_slice(&rhs.per_kind_match_ns);
    }
}
