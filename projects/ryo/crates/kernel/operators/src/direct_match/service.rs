//! Direct-pull canonical executor composing isolated profiled concept ports statically.

use super::concepts::program_ir::schema::DirectoryGate;
use super::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use super::schema::{
    DagCoverageSummary, DirectHit, DirectProgram, EXECUTION_PROFILE_EMPTY, ExecutionProfile,
    FileContext, FileExecutionOutcome, MATCHER_BREAKDOWN_EMPTY, MatcherBreakdown, ProgramProfile,
    SCREEN_SUMMARY_EMPTY, ScreenSummary, WALK_BREAKDOWN_EMPTY, WalkBreakdown, WalkObserver,
};
use super::types::{
    DirectExtractPlan, DirectMatchScratch, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_walk::schema::WalkAction;
use crate::walk_runner::interface::WalkRunnerServicePort;
use crate::walk_runner::types::{ExtractTarget, WalkMatchTarget, WalkRunInput};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::{Count, Flag, NameText, SyntaxAcceptance};
use std::ops::AddAssign;
use std::sync::Arc;

impl DagCoverageSummary {
    /// Create a zeroed `DecisionDag` coverage summary.
    #[inline]
    #[must_use = "returns a zeroed DAG coverage summary"]
    pub fn empty() -> Self {
        Self {
            direct_leaf_entries: Count(0),
            resume_leaf_entries: Count(0),
            matcher_leaf_entries: Count(0),
            unfused_dag_required: Arc::from([]),
        }
    }
}

impl ScreenSummary {
    /// Create a zeroed screening ROI summary.
    #[inline]
    #[must_use = "returns a zeroed screening summary"]
    pub const fn empty() -> Self {
        SCREEN_SUMMARY_EMPTY
    }
}

impl ProgramProfile {
    /// Create a zeroed static pack cost profile with empty summary slices.
    #[inline]
    #[must_use = "returns a zeroed static program profile"]
    pub fn empty() -> Self {
        Self {
            rules: Count(0),
            clauses: Count(0),
            screened_clauses: Count(0),
            unscreened_clauses: Count(0),
            token_root_clauses: Count(0),
            token_needing_clauses: Count(0),
            cfg_needing_clauses: Count(0),
            window_clauses: Count(0),
            keyed_sibling_edges: Count(0),
            unkeyed_sibling_edges: Count(0),
            descendant_edges: Count(0),
            ancestor_edges: Count(0),
            max_anchor_fanout: Count(0),
            pushed_fact_predicates: Count(0),
            unpushed_fact_predicates: Count(0),
            high_fanout_kinds: Arc::from([]),
            clause_owners: Arc::from([]),
            unscreened_rules: Arc::from([]),
            token_root_rules: Arc::from([]),
            unkeyed_sibling_rules: Arc::from([]),
            descendant_rules: Arc::from([]),
            cfg_rules: Arc::from([]),
            rule_profiles: Arc::from([]),
            shared_prefix_groups: Arc::from([]),
            screen_summary: SCREEN_SUMMARY_EMPTY,
            dag_coverage: DagCoverageSummary::empty(),
        }
    }
}

impl MatcherBreakdown {
    /// Create a zeroed matcher nanosecond breakdown.
    #[inline]
    #[must_use = "returns a zeroed matcher timing breakdown"]
    pub const fn empty() -> Self {
        MATCHER_BREAKDOWN_EMPTY
    }
}

impl WalkBreakdown {
    /// Create a zeroed walk nanosecond breakdown.
    #[inline]
    #[must_use = "returns a zeroed walk timing breakdown"]
    pub const fn empty() -> Self {
        WALK_BREAKDOWN_EMPTY
    }
}

impl ExecutionProfile {
    /// Create a zeroed execution profile with empty per-rule, per-clause, and per-kind vectors.
    #[inline]
    #[must_use = "returns a zeroed live execution profile"]
    pub const fn empty() -> Self {
        EXECUTION_PROFILE_EMPTY
    }
}

/// Optional ordinary match program passed into the single canonical file execution pipeline.
#[derive(Clone, Copy)]
enum MatchProgramSlot<'a> {
    /// Extraction-only execution (no ordinary match program).
    None,
    /// Ordinary matching active against this compiled program.
    Active(&'a DirectProgram),
}

/// Merge streamed chunks ahead of tail hits, pruning syntax-dependent findings on rejection.
fn merge_streamed_hits(
    match_prog: MatchProgramSlot<'_>,
    mut streamed_hits: Vec<DirectHit>,
    mut outcome: FileExecutionOutcome,
) -> FileExecutionOutcome {
    if !streamed_hits.is_empty() {
        if outcome.acceptance == SyntaxAcceptance::Rejected {
            match match_prog {
                MatchProgramSlot::Active(program) => {
                    streamed_hits.retain(|hit| {
                        program
                            .body
                            .syntax_independent_rules
                            .get(hit.rule.0)
                            .copied()
                            == Some(Flag::Raised)
                    });
                }
                MatchProgramSlot::None => streamed_hits.clear(),
            }
        }
        streamed_hits.extend(outcome.hits);
        outcome.hits = streamed_hits;
    }
    outcome
}

/// Execute one canonical single-session file walk (screened or diagnosed) using `svc`'s owned scratch.
macro_rules! run_canonical_file {
    (
        svc: $svc:expr,
        match_prog: $match_prog:expr,
        extract: $extract:expr,
        file: $file:expr,
        source: $source:expr,
        observer: $observer:expr,
        on_hits: $on_hits:expr,
        screen_skip: $screen_skip:expr,
    ) => {{
        let svc = &mut *$svc;
        let match_prog: MatchProgramSlot<'_> = $match_prog;
        let mut extract: DirectExtractPlan<'_> = $extract;
        let file: FileContext<'_> = $file;
        let source: ByteSlice<'_> = $source;
        let observer: &mut WalkObserver<'_> = $observer;
        let mut on_hits = $on_hits;
        if let WalkObserver::Profiled(profile) = observer {
            profile.files_seen.0 += 1;
        }
        let mut match_admitted = Flag::Lowered;
        if let MatchProgramSlot::Active(program) = match_prog {
            match_admitted = svc
                .instruments
                .measure(PointName::from(module_path!()), || {
                    svc.runner
                        .screen_file(&mut svc.scratch.runner, program, file, source)
                });
        }
        let mut extract_admitted = Flag::Lowered;
        if let DirectExtractPlan::Extract { program: ext, .. } = &extract
            && !ext.specs.is_empty()
        {
            extract_admitted = svc
                .instruments
                .measure(PointName::from(module_path!()), || {
                    svc.runner
                        .screen_file(&mut svc.scratch.runner, &ext.direct, file, source)
                });
        }
        let extract_active = match &extract {
            DirectExtractPlan::None => Flag::Lowered,
            DirectExtractPlan::Extract { program: ext, .. } => {
                if !ext.specs.is_empty() {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        };
        if $screen_skip
            && match_admitted == Flag::Lowered
            && extract_admitted == Flag::Lowered
            && extract_active == Flag::Lowered
        {
            if let WalkObserver::Profiled(profile) = observer {
                profile.files_screened_out.0 += 1;
            }
            Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Accepted,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            })
        } else {
            if let WalkObserver::Profiled(profile) = observer {
                profile.files_parsed.0 += 1;
            }
            let before_rows = match &extract {
                DirectExtractPlan::None => 0,
                DirectExtractPlan::Extract { rows, .. } => rows.len(),
            };
            let mut hits = Vec::new();
            let mut diagnostics = Vec::new();
            let mut sink_failed = Flag::Lowered;
            let open_result = {
                let on_hits_mut = &mut on_hits;
                let mut checked_on_hits = |chunk: &[DirectHit]| match (on_hits_mut)(chunk) {
                    Ok(()) => Ok(()),
                    Err(err) => {
                        sink_failed = Flag::Raised;
                        Err(err)
                    }
                };
                let match_target = match (match_prog, match_admitted) {
                    (MatchProgramSlot::Active(program), Flag::Raised) => WalkMatchTarget::Collect {
                        program,
                        results: &mut hits,
                    },
                    _ => WalkMatchTarget::None,
                };
                let extract_target = match (&mut extract, extract_admitted) {
                    (DirectExtractPlan::Extract { program: ext, rows }, Flag::Raised) => {
                        ExtractTarget::Collect { program: ext, rows }
                    }
                    _ => ExtractTarget::None,
                };
                let mut consumer = R::Consumer::from((
                    &svc.runner,
                    &mut svc.scratch.runner,
                    WalkRunInput {
                        match_target,
                        extract: extract_target,
                        file,
                        source,
                        observer: &mut *observer,
                        on_hits: &mut checked_on_hits,
                        diagnostics: &mut diagnostics,
                    },
                ));
                P::Session::from((
                    svc.provider,
                    TreeSessionContext {
                        consumer: &mut consumer,
                        storage: &mut svc.scratch.storage,
                    },
                ))
                .open_tree(file.path, source)
            };
            match open_result {
                Ok(SyntaxAcceptance::Undetermined) => Err(WalkError::Library),
                Err(err) if sink_failed == Flag::Raised || err != WalkError::Rejected => Err(err),
                other => {
                    let acceptance = match other {
                        Ok(acc) => acc,
                        Err(_) => SyntaxAcceptance::Rejected,
                    };
                    if acceptance == SyntaxAcceptance::Rejected {
                        if let DirectExtractPlan::Extract { rows, .. } = &mut extract {
                            rows.truncate(before_rows);
                        }
                        match match_prog {
                            MatchProgramSlot::Active(program) => {
                                hits.retain(|hit| {
                                    program
                                        .body
                                        .syntax_independent_rules
                                        .get(hit.rule.0)
                                        .copied()
                                        == Some(Flag::Raised)
                                });
                            }
                            MatchProgramSlot::None => hits.clear(),
                        }
                    }
                    if let WalkObserver::Profiled(profile) = observer {
                        for hit in &hits {
                            profile.emitted_hits.0 += 1;
                            if profile.per_rule_emitted.len() <= hit.rule.0 {
                                profile.per_rule_emitted.resize(hit.rule.0 + 1, Count(0));
                            }
                            if let Some(slot) = profile.per_rule_emitted.get_mut(hit.rule.0) {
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
        }
    }};
}

/// Per-worker direct-pull execution service owning reusable provider and walk-runner scratch.
pub(super) struct DirectMatchService<'a, P: SyntaxTreeProviderServicePort, R, I> {
    /// Syntax-tree provider opening native trees for admitted files.
    provider: &'a P,
    /// Stateless walk runner executing screening, tree/lexical walks, and evaluation.
    runner: R,
    /// Performance instrumentation recorder.
    instruments: I,
    /// Reusable per-worker scratch buffers allocated once at service construction.
    scratch: DirectMatchScratch<P::Storage>,
}

impl<'a, P, R, I> DirectMatchService<'a, P, R, I>
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    /// Construct a new per-worker direct-match service bound to `provider`, `runner`, and `instruments`.
    pub(super) fn new(provider: &'a P, runner: R, instruments: I) -> Self {
        let storage = provider.storage();
        let runner_scratch = runner.new_scratch();
        Self {
            provider,
            runner,
            instruments,
            scratch: DirectMatchScratch {
                storage,
                runner: runner_scratch,
            },
        }
    }
}

/// Streaming session handle borrowing one `DirectMatchService` and one `DirectHitSinkServicePort`.
pub(super) struct DirectMatchStreamReader<'a, Owner, H> {
    /// Mutable borrow of the owning per-worker direct-match service.
    owner: &'a mut Owner,
    /// Mutable borrow of the caller-supplied streaming hit sink.
    hit_sink: &'a mut H,
}

impl<'a, Owner, H> DirectMatchStreamReader<'a, Owner, H> {
    /// Bind a per-worker direct-match service and caller streaming sink for one streaming session.
    #[inline]
    pub(super) fn with(bind: DirectMatchStreamBind<'a, Owner, H>) -> Self {
        Self {
            owner: bind.service,
            hit_sink: bind.sink,
        }
    }
}

impl<'a, Owner, H> From<DirectMatchStreamBind<'a, Owner, H>>
    for DirectMatchStreamReader<'a, Owner, H>
{
    #[inline]
    fn from(bind: DirectMatchStreamBind<'a, Owner, H>) -> Self {
        Self::with(bind)
    }
}

impl<P, R, I, H> DirectMatchStreamServicePort
    for DirectMatchStreamReader<'_, DirectMatchService<'_, P, R, I>, H>
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
    H: DirectHitSinkServicePort,
{
    fn execute_and_extract_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let start = self
            .owner
            .instruments
            .enter(PointName::from(module_path!()));
        let mut observer = WalkObserver::Quiet;
        let outcome = run_canonical_file!(
            svc: &mut *self.owner,
            match_prog: MatchProgramSlot::Active(request.program),
            extract: request.extract,
            file: request.file,
            source: request.source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| self.hit_sink.on_hits(chunk),
            screen_skip: true,
        );
        self.owner.instruments.leave(start, &[]);
        outcome
    }

    fn execute_and_extract_diagnosed_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Quiet;
        run_canonical_file!(
            svc: &mut *self.owner,
            match_prog: MatchProgramSlot::Active(request.program),
            extract: request.extract,
            file: request.file,
            source: request.source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| self.hit_sink.on_hits(chunk),
            screen_skip: false,
        )
    }

    fn execute_and_extract_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Profiled(request.profile);
        run_canonical_file!(
            svc: &mut *self.owner,
            match_prog: MatchProgramSlot::Active(request.program),
            extract: request.extract,
            file: request.file,
            source: request.source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| self.hit_sink.on_hits(chunk),
            screen_skip: true,
        )
    }

    fn execute_and_extract_diagnosed_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Profiled(request.profile);
        run_canonical_file!(
            svc: &mut *self.owner,
            match_prog: MatchProgramSlot::Active(request.program),
            extract: request.extract,
            file: request.file,
            source: request.source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| self.hit_sink.on_hits(chunk),
            screen_skip: false,
        )
    }
}

impl<P: SyntaxTreeProviderServicePort, R: WalkRunnerServicePort, I: Instruments>
    DirectMatchServicePort for DirectMatchService<'_, P, R, I>
{
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = DirectMatchStreamReader<'a, Self, H>
    where
        Self: 'a;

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
    ) -> Result<FileExecutionOutcome, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut observer = WalkObserver::Quiet;
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: DirectExtractPlan::None,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: true,
        )
        .map(|out| merge_streamed_hits(match_prog, streamed_hits, out));
        self.instruments.leave(start, &[]);
        outcome
    }

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut observer = WalkObserver::Quiet;
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: DirectExtractPlan::None,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: false,
        )
        .map(|out| merge_streamed_hits(match_prog, streamed_hits, out));
        self.instruments.leave(start, &[]);
        outcome
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Profiled(profile);
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: DirectExtractPlan::None,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: true,
        )?;
        Ok(merge_streamed_hits(match_prog, streamed_hits, outcome))
    }

    fn extract_rows(
        &mut self,
        program: &ExtractProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if program.specs.is_empty() {
            return Ok(());
        }
        let mut observer = WalkObserver::Quiet;
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: MatchProgramSlot::None,
            extract: DirectExtractPlan::Extract { program, rows: out },
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |_: &[DirectHit]| Ok(()),
            screen_skip: true,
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
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Quiet;
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: extract,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: true,
        )?;
        Ok(merge_streamed_hits(match_prog, streamed_hits, outcome))
    }

    fn execute_and_extract_diagnosed(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Quiet;
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: extract,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: false,
        )?;
        Ok(merge_streamed_hits(match_prog, streamed_hits, outcome))
    }

    fn execute_and_extract_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Profiled(profile);
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: extract,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: true,
        )?;
        Ok(merge_streamed_hits(match_prog, streamed_hits, outcome))
    }

    fn execute_and_extract_diagnosed_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let mut observer = WalkObserver::Profiled(profile);
        let mut streamed_hits = Vec::new();
        let match_prog = MatchProgramSlot::Active(program);
        let outcome = run_canonical_file!(
            svc: self,
            match_prog: match_prog,
            extract: extract,
            file: file,
            source: source,
            observer: &mut observer,
            on_hits: |chunk: &[DirectHit]| {
                streamed_hits.extend_from_slice(chunk);
                Ok(())
            },
            screen_skip: false,
        )?;
        Ok(merge_streamed_hits(match_prog, streamed_hits, outcome))
    }
}

/// Element-wise add `Count` vectors inside `ExecutionProfile::add_assign`.
macro_rules! add_count_slice {
    ($dst:expr, $src:expr) => {{
        let dst = &mut $dst;
        let src = &$src;
        if dst.len() < src.len() {
            dst.resize(src.len(), Count(0));
        }
        for (dst_item, src_item) in dst.iter_mut().zip(src) {
            dst_item.0 += src_item.0;
        }
    }};
}

/// Element-wise add nanosecond `u64` vectors inside `ExecutionProfile::add_assign`.
macro_rules! add_ns_slice {
    ($dst:expr, $src:expr) => {{
        let dst = &mut $dst;
        let src = &$src;
        if dst.len() < src.len() {
            dst.resize(src.len(), 0);
        }
        for (dst_item, src_item) in dst.iter_mut().zip(src) {
            *dst_item += *src_item;
        }
    }};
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
        add_count_slice!(self.per_rule_dispatches, rhs.per_rule_dispatches);
        add_count_slice!(self.per_rule_hits, rhs.per_rule_hits);
        add_count_slice!(self.per_rule_emitted, rhs.per_rule_emitted);
        add_count_slice!(self.per_clause_dispatches, rhs.per_clause_dispatches);
        add_count_slice!(self.per_clause_hits, rhs.per_clause_hits);
        add_count_slice!(self.per_kind_nodes, rhs.per_kind_nodes);
        add_count_slice!(self.per_kind_fast_gate, rhs.per_kind_fast_gate);
        add_count_slice!(self.per_kind_dispatches, rhs.per_kind_dispatches);
        add_ns_slice!(self.per_rule_ns, rhs.per_rule_ns);
        add_ns_slice!(self.per_clause_ns, rhs.per_clause_ns);
        add_ns_slice!(self.per_kind_gate_ns, rhs.per_kind_gate_ns);
        add_ns_slice!(self.per_kind_match_ns, rhs.per_kind_match_ns);
    }
}
