//! Stateless direct-pull executor coordinating `direct_walk`, `matcher`, and `evaluator`.

use super::concepts::compiler::interface::CompilerServicePort;
use super::concepts::evaluator::interface::EvaluatorServicePort;
use super::concepts::matcher::interface::{MatcherScratch, MatcherServicePort, NodeContext};
use super::interface::{DirectCompileServicePort, DirectExecuteServicePort};
use super::schema::{
    ClauseId, DirectCompileError, DirectHit, DirectProgram, DirectoryGate, ExecutionProfile,
    HitFactors, LiteralScreen, MaxByteOffset, RegexScreen, StructuralHit,
};
use crate::direct_walk;
use crate::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use crate::direct_walk::schema::{AncestorFrame, FileSelection, WalkAction};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, Flag, GrammarClosure, NameText, SyntaxAcceptance, TokenDemand,
};
use ryo_plan::pattern_plan::types::MatchPlan;

/// Static zero-overhead execution-counter sink (monomorphized so unprofiled `execute` emits zero instructions).
trait ProfileSink {
    /// Record one file entering execution.
    fn on_file_seen(&mut self);
    /// Record one file rejected before parsing.
    fn on_file_screened_out(&mut self);
    /// Record one file parsed and walked.
    fn on_file_parsed(&mut self);
    /// Record one AST node visited.
    fn on_node(&mut self);
    /// Record one anchor dispatch reaching structural matching.
    fn on_dispatch(&mut self, rule: usize);
    /// Record structural hits produced for `rule`.
    fn on_structural_hits(&mut self, rule: usize, count: usize);
    /// Record emitted findings produced for `rule`.
    fn on_emitted(&mut self, rule: usize);
}

/// Zero-sized no-op profile sink for canonical production execution.
struct NullProfile;

impl ProfileSink for NullProfile {
    #[inline]
    fn on_file_seen(&mut self) {}
    #[inline]
    fn on_file_screened_out(&mut self) {}
    #[inline]
    fn on_file_parsed(&mut self) {}
    #[inline]
    fn on_node(&mut self) {}
    #[inline]
    fn on_dispatch(&mut self, _rule: usize) {}
    #[inline]
    fn on_structural_hits(&mut self, _rule: usize, _count: usize) {}
    #[inline]
    fn on_emitted(&mut self, _rule: usize) {}
}

impl ProfileSink for ExecutionProfile {
    #[inline]
    fn on_file_seen(&mut self) {
        self.files_seen.0 += 1;
    }
    #[inline]
    fn on_file_screened_out(&mut self) {
        self.files_screened_out.0 += 1;
    }
    #[inline]
    fn on_file_parsed(&mut self) {
        self.files_parsed.0 += 1;
    }
    #[inline]
    fn on_node(&mut self) {
        self.nodes_visited.0 += 1;
    }
    #[inline]
    fn on_dispatch(&mut self, rule: usize) {
        self.anchor_dispatches.0 += 1;
        if rule >= self.per_rule_dispatches.len() {
            self.per_rule_dispatches.resize(rule + 1, Count(0));
        }
        if let Some(slot) = self.per_rule_dispatches.get_mut(rule) {
            slot.0 += 1;
        }
    }
    #[inline]
    fn on_structural_hits(&mut self, rule: usize, count: usize) {
        self.structural_hits.0 += count;
        if rule >= self.per_rule_hits.len() {
            self.per_rule_hits.resize(rule + 1, Count(0));
        }
        if let Some(slot) = self.per_rule_hits.get_mut(rule) {
            slot.0 += count;
        }
    }
    #[inline]
    fn on_emitted(&mut self, rule: usize) {
        self.emitted_hits.0 += 1;
        if rule >= self.per_rule_emitted.len() {
            self.per_rule_emitted.resize(rule + 1, Count(0));
        }
        if let Some(slot) = self.per_rule_emitted.get_mut(rule) {
            slot.0 += 1;
        }
    }
}

/// Public facade forwarding `DirectCompileServicePort` to the internal compiler concept.
pub(super) struct DirectCompileFacade<C> {
    /// Internal pack compiler.
    compiler: C,
}

impl<C> DirectCompileFacade<C> {
    /// Wrap the internal compiler.
    pub(super) const fn new(compiler: C) -> Self {
        Self { compiler }
    }
}

impl<C: CompilerServicePort> DirectCompileServicePort for DirectCompileFacade<C> {
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError> {
        self.compiler.compile(grammar, plans)
    }
}

/// Worker-local stateless direct-pull execution service bound to one native tree provider.
pub(super) struct DirectExecuteService<'a, P: SyntaxTreeProviderServicePort, Pol, M, E, I> {
    /// Native read-only syntax tree provider (`oxc_tree`, `ra_tree`, `ruff_tree`).
    provider: &'a P,
    /// Language-supplied attribute suppression policy (`PolicyServicePort`).
    policy: &'a Pol,
    /// Reusable worker-local parser storage (e.g., Oxc arena).
    storage: P::Storage,
    /// Stateless structural shape matcher.
    matcher: M,
    /// Surviving-candidate condition/extent/directive evaluator.
    evaluator: E,
    /// Exclusive measurement kit.
    instruments: I,
}

impl<'a, P, Pol, M, E, I> DirectExecuteService<'a, P, Pol, M, E, I>
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    I: Instruments,
{
    /// Allocate reusable parser storage once per worker.
    pub(super) fn new(
        provider: &'a P,
        policy: &'a Pol,
        matcher: M,
        evaluator: E,
        instruments: I,
    ) -> Self {
        let storage = provider.storage();
        Self {
            provider,
            policy,
            storage,
            matcher,
            evaluator,
            instruments,
        }
    }
}

impl<P, Pol, M, E, I> DirectExecuteServicePort for DirectExecuteService<'_, P, Pol, M, E, I>
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    fn enter_directory(
        &self,
        program: &DirectProgram,
        directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        Ok(match &program.directory_gate {
            DirectoryGate::AllDirectories => WalkAction::Descend,
            DirectoryGate::Prefixes(prefixes) => {
                let dir = directory.0.trim_end_matches('/');
                let matches_any = prefixes.iter().any(|prefix| {
                    let pre = prefix.as_ref().trim_end_matches('/');
                    dir.is_empty()
                        || dir == pre
                        || (pre.starts_with(dir) && pre.as_bytes().get(dir.len()) == Some(&b'/'))
                        || (dir.starts_with(pre) && dir.as_bytes().get(pre.len()) == Some(&b'/'))
                });
                if matches_any {
                    WalkAction::Descend
                } else {
                    WalkAction::SkipSubtree
                }
            }
        })
    }

    fn execute(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut ignored = Vec::new();
        let mut null_profile = NullProfile;
        let result = self.execute_file(
            program,
            file,
            source,
            &mut ignored,
            Flag::Lowered,
            &mut null_profile,
        );
        self.instruments.leave(start, &[]);
        result
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut ignored = Vec::new();
        let result = self.execute_file(program, file, source, &mut ignored, Flag::Lowered, profile);
        self.instruments.leave(start, &[]);
        result
    }

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let mut null_profile = NullProfile;
        let result = self.execute_file(
            program,
            file,
            source,
            diagnostics,
            Flag::Raised,
            &mut null_profile,
        );
        self.instruments.leave(start, &[]);
        result
    }
}

impl<P, Pol, M, E, I> DirectExecuteService<'_, P, Pol, M, E, I>
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    /// Screen by path + required literals before parsing, then walk once and evaluate surviving hits.
    fn execute_file<S>(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
        diagnose: Flag,
        profile: &mut S,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        S: ProfileSink,
    {
        profile.on_file_seen();
        let bytes = <&[u8]>::from(source);
        let admitted = screen_clauses(program, &self.evaluator, file, bytes);
        if !admitted.contains(&Flag::Raised) && diagnose == Flag::Lowered {
            profile.on_file_screened_out();
            return Ok(Vec::new());
        }
        profile.on_file_parsed();
        let token_demand = if program
            .clauses
            .iter()
            .zip(&admitted)
            .any(|(clause, &ok)| ok == Flag::Raised && clause.needs_tokens == Flag::Raised)
        {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        };
        let flow_demand = if program
            .clauses
            .iter()
            .zip(&admitted)
            .any(|(clause, &ok)| ok == Flag::Raised && clause.needs_cfg == Flag::Raised)
        {
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Active
        } else {
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant
        };

        let file_descend = compute_file_descend(program, &admitted);
        let has_admitted_token_roots = if program.has_token_roots == Flag::Raised
            && program.clauses.iter().zip(&admitted).any(|(clause, &ok)| {
                ok == Flag::Raised
                    && clause.root.element != ryo_plan::pattern_plan::types::MatchElement::Node
            }) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut results = Vec::new();
        let mut eval_status = Ok(());
        let acceptance = {
            let visitor = DirectWalkVisitor {
                program,
                admitted: &admitted,
                file_descend: &file_descend,
                has_admitted_token_roots,
                token_demand,
                flow_demand,
                file,
                source: bytes,
                policy: self.policy,
                matcher: &self.matcher,
                evaluator: &self.evaluator,
                results: &mut results,
                diagnostics,
                diagnose,
                eval_status: &mut eval_status,
                profile,
            };
            let mut walker =
                direct_walk::concepts::file_walker::factory::new(visitor, self.instruments.clone());
            let mut session = P::Session::from((self.provider, &mut walker, &mut self.storage));
            session.open_tree(file, source, token_demand, flow_demand)?
        };
        eval_status?;
        match acceptance {
            SyntaxAcceptance::Rejected => Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => Err(WalkError::Library),
            SyntaxAcceptance::Accepted => Ok(results),
        }
    }
}

/// Union precomputed subtree descent masks for ONLY the clauses admitted for this file.
fn compute_file_descend(program: &DirectProgram, admitted: &[Flag]) -> Vec<WalkAction> {
    let mut actions = vec![WalkAction::SkipSubtree; program.descend.len()];
    for (clause, &ok) in program.clauses.iter().zip(admitted) {
        if ok != Flag::Raised {
            continue;
        }
        for (action, &flag) in actions.iter_mut().zip(&clause.descend_mask) {
            if flag == Flag::Raised {
                *action = WalkAction::Descend;
            }
        }
    }
    actions
}

/// Closed verdict cache for per-file regex pre-screening.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScreenVerdict {
    /// Regex has not been evaluated on this file yet.
    Pending,
    /// Regex matched this file's bytes.
    Matched,
    /// Regex did not match this file's bytes.
    Missed,
}

/// Evaluate per-file path guards and single-pass literal + regex screens BEFORE parsing.
fn screen_clauses<E>(
    program: &DirectProgram,
    evaluator: &E,
    file: NameText<'_>,
    source: &[u8],
) -> Vec<Flag>
where
    E: EvaluatorServicePort,
{
    let mut path_ok = Vec::with_capacity(program.clauses.len());
    let mut any_path_ok = false;
    for clause in &program.clauses {
        let ok = evaluator.file_guards_hold(&clause.file_guards, &clause.file_or_groups, file);
        if ok {
            any_path_ok = true;
            path_ok.push(Flag::Raised);
        } else {
            path_ok.push(Flag::Lowered);
        }
    }
    if !any_path_ok {
        return path_ok;
    }

    let present = match &program.literal_screen {
        LiteralScreen::Disabled => Vec::new(),
        LiteralScreen::Automaton { ac, pattern_count } => {
            let mut found = vec![Flag::Lowered; *pattern_count];
            for mat in ac.find_overlapping_iter(source) {
                if let Some(slot) = found.get_mut(mat.pattern().as_usize()) {
                    *slot = Flag::Raised;
                }
            }
            found
        }
    };

    let mut any_after_lit = false;
    let mut needs_regex_screen = false;
    for (clause, slot) in program.clauses.iter().zip(&mut path_ok) {
        if *slot == Flag::Lowered {
            continue;
        }
        let literals_ok = clause.literal_groups.iter().all(|group| {
            group
                .iter()
                .any(|&id| present.get(id) == Some(&Flag::Raised))
        });
        if literals_ok {
            any_after_lit = true;
            if !clause.regex_ids.is_empty() {
                needs_regex_screen = true;
            }
        } else {
            *slot = Flag::Lowered;
        }
    }

    if any_after_lit
        && needs_regex_screen
        && let RegexScreen::Patterns(patterns) = &program.regex_screen
    {
        let mut cache = vec![ScreenVerdict::Pending; patterns.len()];
        for (clause, slot) in program.clauses.iter().zip(&mut path_ok) {
            if *slot == Flag::Lowered || clause.regex_ids.is_empty() {
                continue;
            }
            let ok = clause.regex_ids.iter().all(|&id| {
                let state = cache.get(id).copied().unwrap_or(ScreenVerdict::Pending);
                if state != ScreenVerdict::Pending {
                    return state == ScreenVerdict::Matched;
                }
                let matched = patterns.get(id).is_some_and(|entry| {
                    entry.byte_guard.may_match(source) == Flag::Raised
                        && entry.regex.is_match(source)
                });
                if let Some(cell) = cache.get_mut(id) {
                    *cell = if matched {
                        ScreenVerdict::Matched
                    } else {
                        ScreenVerdict::Missed
                    };
                }
                matched
            });
            if !ok {
                *slot = Flag::Lowered;
            }
        }
    }
    path_ok
}

/// Per-file `WalkVisitorServicePort` bridge driving stateless direct-pull matching inside `direct_walk`.
struct DirectWalkVisitor<'a, Pol, M, E, S> {
    /// Compiled pack program.
    program: &'a DirectProgram,
    /// Per-clause admission flags after path + literal pre-screen.
    admitted: &'a [Flag],
    /// Per-file subtree descent table computed from ONLY the admitted clauses.
    file_descend: &'a [WalkAction],
    /// Whether any admitted clause for THIS file has a `Token` or `Element` root.
    has_admitted_token_roots: Flag,
    /// Pre-computed token demand for this file.
    token_demand: TokenDemand,
    /// Pre-computed control-flow demand for this file.
    flow_demand: ryo_language::walk::concepts::syntax_tree::schema::FlowDemand,
    /// Logical file path.
    file: NameText<'a>,
    /// Original UTF-8 source bytes.
    source: &'a [u8],
    /// Language-supplied suppression policy.
    policy: &'a Pol,
    /// Stateless structural shape matcher.
    matcher: &'a M,
    /// Surviving-candidate evaluator.
    evaluator: &'a E,
    /// Final deduplicated hits written before the native tree drops.
    results: &'a mut Vec<DirectHit>,
    /// Parser syntax-error spans collected when the file is rejected.
    diagnostics: &'a mut Vec<ByteSpan>,
    /// Whether caller requested semantic syntax diagnostics on valid parses.
    diagnose: Flag,
    /// Evaluation failure propagated cleanly back to the caller.
    eval_status: &'a mut Result<(), WalkError>,
    /// Zero-overhead monomorphized execution-counter sink.
    profile: &'a mut S,
}

/// Active per-tree session borrowing the native `SyntaxTreeServicePort` for one file.
struct DirectTreeSession<'s, 'a, Pol, M, E, S, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    S: ProfileSink,
    T: SyntaxTreeServicePort,
{
    /// Owning per-file visitor state.
    visitor: &'s mut DirectWalkVisitor<'a, Pol, M, E, S>,
    /// Live read-only native syntax tree.
    tree: &'s T,
    /// Whether any admitted token-root clause has at least one token kind present in `tree`.
    check_tokens: Flag,
    /// Exact token-kind filter for active token-root clauses on this file.
    token_root_selection: TokenSelection,
    /// Compact flat list of admitted node-root clause IDs grouped by `KindBits`.
    active_node_clauses: Vec<ClauseId>,
    /// `(start, end)` range inside `active_node_clauses` per `KindBits` slot.
    active_kind_ranges: Vec<(usize, usize)>,
    /// Whether any admitted clause for a given `KindBits` inspects direct children of the root.
    kind_needs_children: Vec<Flag>,
    /// Whether `>= 2` admitted clauses for a given `KindBits` inspect direct tokens of the root.
    kind_caches_root_tokens: Vec<Flag>,
    /// Admitted wildcard node-root clauses (`kinds.is_empty()`).
    active_any_clauses: Vec<ClauseId>,
    /// Lazily populated line-start offsets shared across visits in this file.
    line_starts: Vec<usize>,
    /// Structurally matched hits collected during the single preorder pass.
    hits: Vec<StructuralHit<T::Node>>,
    /// Extra ancestor frames pushed only when descending into child/descendant edges.
    extra_ancestors: Vec<AncestorFrame<T::Node>>,
    /// Preloaded direct children of the currently visited node (immutable during clause matching).
    root_children: Vec<T::Node>,
    /// Preloaded `NodeFacts` parallel to `root_children`.
    root_child_facts: Vec<NodeFacts>,
    /// Reusable matcher scratch buffers eliminating per-node heap allocations.
    matcher_scratch: MatcherScratch<T::Node>,
    /// Reusable binding-match scratch buffer (zero per-node allocation).
    scratch_matched: Vec<HitFactors<T::Node>>,
    /// Reusable direct-token buffer (zero per-node allocation).
    scratch_tokens: Vec<SyntaxToken>,
}

/// Compute whether token-root matching is active for `tree` and the exact `TokenSelection` mask.
fn active_token_root_selection<T>(
    program: &DirectProgram,
    admitted: &[Flag],
    has_admitted_token_roots: Flag,
    tree: &T,
) -> (Flag, TokenSelection)
where
    T: SyntaxTreeServicePort,
{
    let mut check_tokens = Flag::Lowered;
    let mut token_mask = KindMask::empty();
    let mut token_wildcard = Flag::Lowered;
    if has_admitted_token_roots == Flag::Raised {
        for (clause, &ok) in program.clauses.iter().zip(admitted) {
            if ok != Flag::Raised
                || clause.root.element == ryo_plan::pattern_plan::types::MatchElement::Node
            {
                continue;
            }
            if clause.root_kinds.is_empty() {
                check_tokens = Flag::Raised;
                token_wildcard = Flag::Raised;
            } else {
                for &kind in &clause.root_kinds {
                    if tree.has_token_kind(kind) == Flag::Raised {
                        check_tokens = Flag::Raised;
                        token_mask.insert(kind);
                        if clause.root.uses_index == Flag::Raised {
                            token_wildcard = Flag::Raised;
                        }
                    }
                }
            }
        }
    }
    let selection = if token_wildcard == Flag::Raised {
        TokenSelection::All
    } else {
        TokenSelection::Only(token_mask)
    };
    (check_tokens, selection)
}

impl<'s, 'a, Pol, M, E, S, T> From<(&'s mut DirectWalkVisitor<'a, Pol, M, E, S>, &'s T)>
    for DirectTreeSession<'s, 'a, Pol, M, E, S, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    S: ProfileSink,
    T: SyntaxTreeServicePort,
{
    fn from((visitor, tree): (&'s mut DirectWalkVisitor<'a, Pol, M, E, S>, &'s T)) -> Self {
        let (check_tokens, token_root_selection) = active_token_root_selection(
            visitor.program,
            visitor.admitted,
            visitor.has_admitted_token_roots,
            tree,
        );

        let active_any_clauses: Vec<ClauseId> = visitor
            .program
            .any_kind_clauses
            .iter()
            .copied()
            .filter(|id| visitor.admitted.get(id.0) == Some(&Flag::Raised))
            .collect();
        let any_needs_children = active_any_clauses.iter().any(|id| {
            visitor
                .program
                .clauses
                .get(id.0)
                .is_some_and(|clause| clause.root_needs_children == Flag::Raised)
        });

        let any_token_readers = active_any_clauses
            .iter()
            .filter(|id| {
                visitor
                    .program
                    .clauses
                    .get(id.0)
                    .is_some_and(|clause| clause.root_needs_tokens == Flag::Raised)
            })
            .count();

        let kind_count = visitor.program.by_kind.len();
        let mut active_node_clauses = Vec::new();
        let mut active_kind_ranges = Vec::with_capacity(kind_count);
        let mut kind_needs_children = Vec::with_capacity(kind_count);
        let mut kind_caches_root_tokens = Vec::with_capacity(kind_count);
        for bucket in &visitor.program.by_kind {
            let start = active_node_clauses.len();
            let mut needs = any_needs_children;
            let mut token_readers = any_token_readers;
            for &id in bucket {
                if visitor.admitted.get(id.0) == Some(&Flag::Raised) {
                    active_node_clauses.push(id);
                    if let Some(clause) = visitor.program.clauses.get(id.0) {
                        if clause.root_needs_children == Flag::Raised {
                            needs = true;
                        }
                        if clause.root_needs_tokens == Flag::Raised {
                            token_readers += 1;
                        }
                    }
                }
            }
            let end = active_node_clauses.len();
            active_kind_ranges.push((start, end));
            kind_needs_children.push(if needs { Flag::Raised } else { Flag::Lowered });
            kind_caches_root_tokens.push(if token_readers >= 2 {
                Flag::Raised
            } else {
                Flag::Lowered
            });
        }

        Self {
            visitor,
            tree,
            check_tokens,
            token_root_selection,
            active_node_clauses,
            active_kind_ranges,
            kind_needs_children,
            kind_caches_root_tokens,
            active_any_clauses,
            line_starts: Vec::new(),
            hits: Vec::new(),
            extra_ancestors: Vec::new(),
            root_children: Vec::new(),
            root_child_facts: Vec::new(),
            matcher_scratch: MatcherScratch::default(),
            scratch_matched: Vec::new(),
            scratch_tokens: Vec::new(),
        }
    }
}

impl<'a, Pol, M, E, S> WalkVisitorServicePort for DirectWalkVisitor<'a, Pol, M, E, S>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    S: ProfileSink,
{
    fn enter_directory(&mut self, _directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse(self.token_demand, self.flow_demand))
    }

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.diagnostics.push(span);
    }

    type Session<'s, T: SyntaxTreeServicePort + 's>
        = DirectTreeSession<'s, 'a, Pol, M, E, S, T>
    where
        Self: 's;
}

impl<Pol, M, E, S, T> Drop for DirectTreeSession<'_, '_, Pol, M, E, S, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    S: ProfileSink,
    T: SyntaxTreeServicePort,
{
    fn drop(&mut self) {
        if self.visitor.diagnose == Flag::Raised {
            self.tree.semantic_diagnostics(self.visitor.diagnostics);
        }
        if self.hits.is_empty() {
            return;
        }
        let hits = std::mem::take(&mut self.hits);
        match self.visitor.evaluator.evaluate(
            self.visitor.program,
            self.tree,
            self.visitor.policy,
            self.visitor.file,
            self.visitor.source,
            hits,
        ) {
            Ok(published) => {
                for hit in &published {
                    self.visitor.profile.on_emitted(hit.rule);
                }
                *self.visitor.results = published;
            }
            Err(err) => *self.visitor.eval_status = Err(err),
        }
    }
}

impl<Pol, M, E, S, T> NodeVisitorServicePort<T::Node> for DirectTreeSession<'_, '_, Pol, M, E, S, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    S: ProfileSink,
    T: SyntaxTreeServicePort,
{
    fn visit(
        &mut self,
        step: VisitStep<'_, T::Node>,
        _children_out: &mut Vec<T::Node>,
    ) -> Result<WalkAction, WalkError> {
        self.visitor.profile.on_node();
        let program = self.visitor.program;
        let kind_idx = usize::from(u16::from(step.facts.kind));
        let kind_clauses = match self.active_kind_ranges.get(kind_idx) {
            Some(&(range_lo, range_hi)) => self
                .active_node_clauses
                .get(range_lo..range_hi)
                .ok_or(WalkError::Library)?,
            None => &[],
        };
        let any_clauses = &self.active_any_clauses;
        let check_tokens = self.check_tokens == Flag::Raised;
        let has_node_work = !kind_clauses.is_empty() || !any_clauses.is_empty();

        if has_node_work || check_tokens {
            self.extra_ancestors.clear();
            let flag_at = |table: &[Flag]| {
                if has_node_work {
                    table.get(kind_idx).copied().unwrap_or(Flag::Lowered)
                } else {
                    Flag::Lowered
                }
            };
            let (root_children_valid, root_child_kinds) = maybe_preload_children(
                flag_at(&self.kind_needs_children),
                self.tree,
                step.node,
                &mut self.root_children,
                &mut self.root_child_facts,
            );
            let node_bytes = if has_node_work {
                slice_span_bytes(self.visitor.source, step.facts.span)?
            } else {
                &[]
            };
            self.matcher_scratch.root_tokens_valid = Flag::Lowered;
            self.matcher_scratch.cache_root_tokens = flag_at(&self.kind_caches_root_tokens);
            let mut ctx = NodeContext {
                tree: self.tree,
                source: self.visitor.source,
                line_starts: &mut self.line_starts,
                base_ancestors: step.ancestors,
                extra_ancestors: &mut self.extra_ancestors,
                root_children: &self.root_children,
                root_child_facts: &self.root_child_facts,
                root_children_valid,
                siblings: step.siblings,
                sibling_index: step.sibling_index,
                scratch: &mut self.matcher_scratch,
            };
            if has_node_work {
                match_node_clauses(
                    &NodeClauseVisit {
                        program,
                        matcher: self.visitor.matcher,
                        node: step.node,
                        facts: step.facts,
                        kind_clauses,
                        any_clauses,
                        root_children_valid,
                        root_child_kinds,
                        node_bytes,
                    },
                    &mut ctx,
                    &mut self.scratch_matched,
                    &mut self.hits,
                    self.visitor.profile,
                )?;
            }
            if check_tokens {
                self.scratch_tokens.clear();
                self.tree.tokens(
                    step.node,
                    self.token_root_selection,
                    &mut self.scratch_tokens,
                );
                let tok = TokenVisit {
                    program,
                    admitted: self.visitor.admitted,
                    matcher: self.visitor.matcher,
                    owner: AncestorFrame {
                        node: step.node,
                        facts: step.facts,
                    },
                    tokens: &self.scratch_tokens,
                };
                match_node_tokens(
                    &tok,
                    &mut ctx,
                    &mut self.scratch_matched,
                    &mut self.hits,
                    self.visitor.profile,
                )?;
            }
        }

        Ok(self
            .visitor
            .file_descend
            .get(kind_idx)
            .copied()
            .unwrap_or(WalkAction::Descend))
    }
}

/// Borrowed inputs for evaluating active node-root clauses on one visited production.
struct NodeClauseVisit<'a, M, Node> {
    /// Compiled pack program.
    program: &'a DirectProgram,
    /// Stateless matcher service.
    matcher: &'a M,
    /// Visited node handle.
    node: Node,
    /// Visited node structural facts.
    facts: NodeFacts,
    /// Admitted kind-specific clauses for `facts.kind`.
    kind_clauses: &'a [ClauseId],
    /// Admitted wildcard-kind clauses.
    any_clauses: &'a [ClauseId],
    /// Whether `root_child_kinds` was preloaded for `node`.
    root_children_valid: Flag,
    /// Union `KindMask` of direct children of `node`.
    root_child_kinds: KindMask,
    /// Source slice covering `facts.span`.
    node_bytes: &'a [u8],
}

/// Evaluate all active node-root clauses for one visited production, applying O(1) root pre-guards.
fn match_node_clauses<M, T, S>(
    visit: &NodeClauseVisit<'_, M, T::Node>,
    ctx: &mut NodeContext<'_, T>,
    scratch_matched: &mut Vec<HitFactors<T::Node>>,
    hits: &mut Vec<StructuralHit<T::Node>>,
    profile: &mut S,
) -> Result<(), WalkError>
where
    M: MatcherServicePort,
    T: SyntaxTreeServicePort,
    S: ProfileSink,
{
    for &clause_id in visit.kind_clauses.iter().chain(visit.any_clauses.iter()) {
        let clause = visit
            .program
            .clauses
            .get(clause_id.0)
            .ok_or(WalkError::Library)?;
        if clause_passes_root_guards(
            clause,
            visit.facts.span,
            visit.root_children_valid,
            &visit.root_child_kinds,
            visit.node_bytes,
        ) == Flag::Lowered
        {
            continue;
        }
        profile.on_dispatch(clause.rule);
        scratch_matched.clear();
        visit
            .matcher
            .match_root(ctx, visit.node, visit.facts, clause, scratch_matched)?;
        let produced = scratch_matched.len();
        if produced > 0 {
            profile.on_structural_hits(clause.rule, produced);
        }
        hits.extend(scratch_matched.drain(..).map(|factors| StructuralHit {
            clause: clause_id,
            factors,
        }));
    }
    Ok(())
}

/// Check O(1) precomputed span-bound, child-kind, and required-needle guards on the visited node.
fn clause_passes_root_guards(
    clause: &crate::direct_match::schema::CompiledClause,
    root_span: ByteSpan,
    root_children_valid: Flag,
    root_child_kinds: &KindMask,
    node_bytes: &[u8],
) -> Flag {
    if let MaxByteOffset::AtMost(limit) = clause.max_root_end
        && u32::from(root_span.end) > u32::from(limit)
    {
        return Flag::Lowered;
    }
    if root_children_valid == Flag::Raised
        && !clause
            .required_child_masks
            .iter()
            .all(|req| root_child_kinds.intersects(req) == Flag::Raised)
    {
        return Flag::Lowered;
    }
    clause.root_required_needle.matches(node_bytes)
}

/// Slice `source` by `span`, failing loudly on out-of-bounds spans.
fn slice_span_bytes(source: &[u8], span: ByteSpan) -> Result<&[u8], WalkError> {
    let start = usize::try_from(u32::from(span.start)).map_err(|_error| WalkError::Library)?;
    let end = usize::try_from(u32::from(span.end)).map_err(|_error| WalkError::Library)?;
    source.get(start..end).ok_or(WalkError::Library)
}

/// Preload direct children, their `NodeFacts`, and their union `KindMask` when needed.
fn maybe_preload_children<T>(
    preload: Flag,
    tree: &T,
    node: T::Node,
    children: &mut Vec<T::Node>,
    facts: &mut Vec<NodeFacts>,
) -> (Flag, KindMask)
where
    T: SyntaxTreeServicePort,
{
    if preload == Flag::Lowered {
        return (Flag::Lowered, KindMask::empty());
    }
    children.clear();
    facts.clear();
    tree.children(node, children);
    facts.reserve(children.len());
    let mut kinds = KindMask::empty();
    for &child in children.iter() {
        let child_facts = tree.node(child);
        kinds.insert(child_facts.kind);
        facts.push(child_facts);
    }
    (Flag::Raised, kinds)
}

/// Borrowed inputs for matching admitted token-root clauses on one visited node.
struct TokenVisit<'a, M, Node> {
    /// Compiled pack program.
    program: &'a DirectProgram,
    /// Per-clause file admission flags.
    admitted: &'a [Flag],
    /// Stateless matcher service.
    matcher: &'a M,
    /// Enclosing AST node frame.
    owner: AncestorFrame<Node>,
    /// Filtered direct tokens of `owner`.
    tokens: &'a [SyntaxToken],
}

/// Evaluate admitted token-root clauses over the filtered direct tokens of one visited node.
fn match_node_tokens<M, T, S>(
    visit: &TokenVisit<'_, M, T::Node>,
    ctx: &mut NodeContext<'_, T>,
    scratch_matched: &mut Vec<HitFactors<T::Node>>,
    hits: &mut Vec<StructuralHit<T::Node>>,
    profile: &mut S,
) -> Result<(), WalkError>
where
    M: MatcherServicePort,
    T: SyntaxTreeServicePort,
    S: ProfileSink,
{
    for (tok_pos, &token) in visit.tokens.iter().enumerate() {
        let tok_idx = usize::from(u16::from(token.kind));
        let tok_clauses = visit
            .program
            .token_by_kind
            .get(tok_idx)
            .map_or(&[][..], Box::as_ref);
        for &clause_id in tok_clauses
            .iter()
            .chain(visit.program.any_token_clauses.iter())
        {
            if visit.admitted.get(clause_id.0) != Some(&Flag::Raised) {
                continue;
            }
            let clause = visit
                .program
                .clauses
                .get(clause_id.0)
                .ok_or(WalkError::Library)?;
            profile.on_dispatch(clause.rule);
            scratch_matched.clear();
            visit.matcher.match_token_root(
                ctx,
                visit.owner,
                token,
                Count(tok_pos),
                clause,
                scratch_matched,
            )?;
            let produced = scratch_matched.len();
            if produced > 0 {
                profile.on_structural_hits(clause.rule, produced);
            }
            for factors in scratch_matched.drain(..) {
                hits.push(StructuralHit {
                    clause: clause_id,
                    factors,
                });
            }
        }
    }
    Ok(())
}
