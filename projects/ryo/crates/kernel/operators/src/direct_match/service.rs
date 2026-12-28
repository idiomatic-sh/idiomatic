//! Thin stateless canonical direct-pull executor composing isolated profiled concept ports statically.

use super::interface::DirectMatchServicePort;
use super::schema::internal::DirectoryGate;
use super::schema::{
    DirectHit, DirectHitSink, DirectMatchScratch, DirectProgram, ExecutionObserver,
    ExecutionOptions, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    ProfileSink, ProfiledObserver, QuietObserver, RuleOrdinal, ScreenMode, SourceBytes,
    StreamExecutionRequest,
};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_walk::schema::WalkAction;
use crate::walk_runner::interface::WalkRunnerServicePort;
use crate::walk_runner::types::{ExtractTarget, MatchTarget, WalkRunInput, WalkRunnerScratch};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{Count, Flag, NameText, SyntaxAcceptance};
use std::ops::AddAssign;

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
    /// Pre-parse screening policy (`Screened` vs `Diagnosed`).
    mode: ScreenMode,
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

/// Zero-sized no-op hit sink used for extraction-only runs (`MatchProgramSlot::None`).
struct NoopHitSink;

impl DirectHitSink for NoopHitSink {
    #[inline]
    fn on_hits(&mut self, _hits: &[DirectHit]) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Thin forwarding sink tracking per-rule emitted counts only when profiling is enabled.
struct CountingHitSink<'a, H> {
    /// Downstream caller hit sink receiving bounded finalized chunks.
    inner: &'a mut H,
    /// Raised iff profiling counters must be accumulated for streamed chunks.
    profiled: Flag,
    /// Per-rule emitted counts across streamed chunks (empty when `profiled == Flag::Lowered`).
    rule_counts: Vec<Count>,
}

impl<H> DirectHitSink for CountingHitSink<'_, H>
where
    H: DirectHitSink,
{
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        if self.profiled == Flag::Raised {
            for hit in hits {
                if self.rule_counts.len() <= hit.rule.0 {
                    self.rule_counts.resize(hit.rule.0 + 1, Count(0));
                }
                if let Some(slot) = self.rule_counts.get_mut(hit.rule.0) {
                    slot.0 += 1;
                }
            }
        }
        self.inner.on_hits(hits)
    }
}

/// Stateless direct-pull execution service wiring a syntax-tree provider, walk runner, and instrumentation.
pub(super) struct DirectMatchService<'a, P: SyntaxTreeProviderServicePort, R, I> {
    /// Syntax-tree provider opening native trees for admitted files.
    provider: &'a P,
    /// Stateless walk runner executing screening, tree/lexical walks, and evaluation.
    runner: R,
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<'a, P, R, I> DirectMatchService<'a, P, R, I>
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    /// Construct a new stateless direct-match service bound to `provider`, `runner`, and `instruments`.
    pub(super) const fn new(provider: &'a P, runner: R, instruments: I) -> Self {
        Self {
            provider,
            runner,
            instruments,
        }
    }

    /// Screen active match and extract programs before opening a native syntax tree.
    fn screen_canonical_file(
        &self,
        runner_scratch: &mut WalkRunnerScratch,
        match_prog: MatchProgramSlot<'_>,
        extract: &ExtractPlan<'_>,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> FileAdmission {
        let mut match_admitted = Flag::Lowered;
        if let MatchProgramSlot::Active(program) = match_prog {
            match_admitted = self
                .instruments
                .measure(PointName::from(module_path!()), || {
                    self.runner.screen_file(runner_scratch, program, file, src)
                });
        }
        let mut extract_admitted = Flag::Lowered;
        if let ExtractPlan::Extract { program: ext, .. } = extract
            && ext.is_empty() == Flag::Lowered
        {
            extract_admitted = self
                .instruments
                .measure(PointName::from(module_path!()), || {
                    self.runner
                        .screen_file(runner_scratch, &ext.direct, file, src)
                });
        }
        FileAdmission {
            match_admitted,
            extract_admitted,
        }
    }

    /// Execute ONE canonical pipeline for a file under monomorphized zero-cost `observer: &mut O`,
    /// streaming bounded finalized hit chunks into `hit_sink`.
    fn run_canonical_file<O, H>(
        &self,
        scratch: &mut DirectMatchScratch<P::Storage>,
        req: CanonicalFileRequest<'_>,
        observer: &mut O,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        O: ExecutionObserver,
        H: DirectHitSink,
    {
        observer.on_file_seen();
        let raw: &[u8] = req.source.into();
        let src = SourceBytes(raw);
        let admission = self.screen_canonical_file(
            &mut scratch.runner,
            req.match_prog,
            &req.extract,
            req.file,
            src,
        );
        let extract_active = match &req.extract {
            ExtractPlan::None => Flag::Lowered,
            ExtractPlan::Extract { program: ext, .. } => {
                if ext.is_empty() == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        };
        if req.mode == ScreenMode::Screened
            && admission.match_admitted == Flag::Lowered
            && admission.extract_admitted == Flag::Lowered
            && extract_active == Flag::Lowered
        {
            observer.on_file_screened_out();
            return Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Accepted,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            });
        }
        self.open_and_run_canonical_file(scratch, req, src, admission, observer, hit_sink)
    }

    /// Execute ONE canonical pipeline collecting all streamed chunks plus tail into `outcome.hits`.
    fn run_canonical_collecting<O>(
        &self,
        scratch: &mut DirectMatchScratch<P::Storage>,
        req: CanonicalFileRequest<'_>,
        observer: &mut O,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        O: ExecutionObserver,
    {
        let match_prog = req.match_prog;
        let mut streamed_hits = Vec::new();
        let mut outcome = self.run_canonical_file(scratch, req, observer, &mut streamed_hits)?;
        if !streamed_hits.is_empty() {
            if outcome.acceptance == SyntaxAcceptance::Rejected {
                match match_prog {
                    MatchProgramSlot::Active(program) => {
                        streamed_hits.retain(|hit| {
                            program.body.is_rule_syntax_independent(hit.rule) == Flag::Raised
                        });
                    }
                    MatchProgramSlot::None => streamed_hits.clear(),
                }
            }
            streamed_hits.extend(outcome.hits);
            outcome.hits = streamed_hits;
        }
        Ok(outcome)
    }

    /// Open ONE provider session running matching, optional extraction, exclusions, and diagnostics,
    /// retaining only syntax-independent findings when `SyntaxAcceptance::Rejected`.
    fn open_and_run_canonical_file<O, H>(
        &self,
        scratch: &mut DirectMatchScratch<P::Storage>,
        mut req: CanonicalFileRequest<'_>,
        src: SourceBytes<'_>,
        admission: FileAdmission,
        observer: &mut O,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        O: ExecutionObserver,
        H: DirectHitSink,
    {
        observer.on_file_parsed();
        let before_rows = match &req.extract {
            ExtractPlan::None => 0,
            ExtractPlan::Extract { rows, .. } => rows.len(),
        };
        let mut hits = Vec::new();
        let mut diagnostics = Vec::new();
        let mut counting_sink = CountingHitSink {
            inner: hit_sink,
            profiled: O::PROFILED,
            rule_counts: Vec::new(),
        };
        let open_result = {
            let match_target = match (req.match_prog, admission.match_admitted) {
                (MatchProgramSlot::Active(program), Flag::Raised) => MatchTarget::Collect {
                    program,
                    results: &mut hits,
                    stream_sink: &mut counting_sink,
                },
                _ => MatchTarget::None,
            };
            let extract_target = match (&mut req.extract, admission.extract_admitted) {
                (ExtractPlan::Extract { program: ext, rows }, Flag::Raised) => {
                    ExtractTarget::Collect { program: ext, rows }
                }
                _ => ExtractTarget::None,
            };
            let mut consumer = R::Consumer::from((
                &self.runner,
                &mut scratch.runner,
                WalkRunInput {
                    match_target,
                    extract: extract_target,
                    file: req.file,
                    source: src,
                    observer,
                    diagnostics: &mut diagnostics,
                },
            ));
            P::Session::from((self.provider, &mut consumer, &mut scratch.storage))
                .open_tree(req.file.path, req.source)
        };
        let acceptance = match open_result {
            Ok(acc) => acc,
            Err(WalkError::Rejected) => SyntaxAcceptance::Rejected,
            Err(err) => return Err(err),
        };
        if acceptance == SyntaxAcceptance::Rejected {
            if let ExtractPlan::Extract { rows, .. } = &mut req.extract {
                rows.truncate(before_rows);
            }
            match req.match_prog {
                MatchProgramSlot::Active(program) => {
                    hits.retain(|hit| {
                        program.body.is_rule_syntax_independent(hit.rule) == Flag::Raised
                    });
                }
                MatchProgramSlot::None => hits.clear(),
            }
        }
        if acceptance == SyntaxAcceptance::Undetermined {
            return Err(WalkError::Library);
        }
        if O::PROFILED == Flag::Raised {
            for (rule_idx, &count) in counting_sink.rule_counts.iter().enumerate() {
                if count.0 > 0 {
                    let keep = acceptance != SyntaxAcceptance::Rejected
                        || matches!(
                            req.match_prog,
                            MatchProgramSlot::Active(program)
                                if program.body.is_rule_syntax_independent(RuleOrdinal(rule_idx))
                                    == Flag::Raised
                        );
                    if keep {
                        observer.on_emitted_rule_count(RuleOrdinal(rule_idx), count);
                    }
                }
            }
        }
        observer.on_emitted_hits(&hits);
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
    type Scratch = DirectMatchScratch<P::Storage>;

    fn new_scratch(&self) -> Self::Scratch {
        DirectMatchScratch::new(self.provider.storage(), self.runner.new_scratch())
    }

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
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        mode: ScreenMode,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut observer = QuietObserver;
        let outcome = self.run_canonical_collecting(
            scratch,
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract: ExtractPlan::None,
                file,
                source,
                mode,
            },
            &mut observer,
        );
        self.instruments.leave(start, &[]);
        outcome
    }

    fn execute_profiled(
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = ProfiledObserver(profile);
        self.run_canonical_collecting(
            scratch,
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::Active(program),
                extract: ExtractPlan::None,
                file,
                source,
                mode: ScreenMode::Screened,
            },
            &mut observer,
        )
    }

    fn extract_rows(
        &self,
        scratch: &mut Self::Scratch,
        program: &ExtractProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if program.is_empty() == Flag::Raised {
            return Ok(());
        }
        let mut observer = QuietObserver;
        let mut noop = NoopHitSink;
        let outcome = self.run_canonical_file(
            scratch,
            CanonicalFileRequest {
                match_prog: MatchProgramSlot::None,
                extract: ExtractPlan::Extract { program, rows: out },
                file,
                source,
                mode: ScreenMode::Screened,
            },
            &mut observer,
            &mut noop,
        )?;
        match outcome.acceptance {
            SyntaxAcceptance::Accepted => Ok(()),
            SyntaxAcceptance::Rejected => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
        }
    }

    fn execute_and_extract(
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        extract: ExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        options: ExecutionOptions<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let req = CanonicalFileRequest {
            match_prog: MatchProgramSlot::Active(program),
            extract,
            file,
            source,
            mode: options.mode,
        };
        match options.profile {
            ProfileSink::Quiet => {
                let mut observer = QuietObserver;
                self.run_canonical_collecting(scratch, req, &mut observer)
            }
            ProfileSink::Profiled(prof) => {
                let mut observer = ProfiledObserver(prof);
                self.run_canonical_collecting(scratch, req, &mut observer)
            }
        }
    }

    fn execute_and_extract_streaming<H>(
        &self,
        scratch: &mut Self::Scratch,
        request: StreamExecutionRequest<'_>,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink,
    {
        let req = CanonicalFileRequest {
            match_prog: MatchProgramSlot::Active(request.program),
            extract: request.extract,
            file: request.file,
            source: request.source,
            mode: request.options.mode,
        };
        match request.options.profile {
            ProfileSink::Quiet => {
                let mut observer = QuietObserver;
                self.run_canonical_file(scratch, req, &mut observer, hit_sink)
            }
            ProfileSink::Profiled(prof) => {
                let mut observer = ProfiledObserver(prof);
                self.run_canonical_file(scratch, req, &mut observer, hit_sink)
            }
        }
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
