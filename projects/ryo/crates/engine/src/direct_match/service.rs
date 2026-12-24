//! Stateless direct-pull executor coordinating `direct_walk`, `matcher`, and `evaluator`.

use super::concepts::compiler::interface::CompilerServicePort;
use super::concepts::evaluator::interface::EvaluatorServicePort;
use super::concepts::matcher::interface::{MatcherServicePort, NodeContext};
use super::interface::{DirectCompileServicePort, DirectExecuteServicePort};
use super::schema::{
    BoundSlot, ClauseId, DirectCompileError, DirectHit, DirectProgram, DirectoryGate,
    LiteralScreen, RegexScreen, StructuralHit,
};
use crate::direct_walk;
use crate::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, WalkVisitorServicePort,
};
use crate::direct_walk::schema::{AncestorFrame, FileSelection, PreorderId, WalkAction};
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
        let result = self.execute_file(program, file, source, &mut ignored, Flag::Lowered);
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
        let result = self.execute_file(program, file, source, diagnostics, Flag::Raised);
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
    fn execute_file(
        &mut self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
        diagnose: Flag,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let bytes = <&[u8]>::from(source);
        let admitted = screen_clauses(program, &self.evaluator, file, bytes);
        if !admitted.contains(&Flag::Raised) && diagnose == Flag::Lowered {
            return Ok(Vec::new());
        }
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
                file,
                source: bytes,
                policy: self.policy,
                matcher: &self.matcher,
                evaluator: &self.evaluator,
                results: &mut results,
                diagnostics,
                diagnose,
                eval_status: &mut eval_status,
            };
            let mut walker =
                direct_walk::concepts::file_walker::factory::new(visitor, self.instruments.clone());
            let mut session = P::Session::from((self.provider, &mut walker, &mut self.storage));
            session.open_tree(file, source, token_demand)?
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
        let ok = evaluator.file_guards_hold(&clause.file_guards, file);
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
                let matched = patterns.get(id).is_some_and(|re| re.is_match(source));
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
struct DirectWalkVisitor<'a, Pol, M, E> {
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
}

/// Active per-tree session borrowing the native `SyntaxTreeServicePort` for one file.
struct DirectTreeSession<'s, 'a, Pol, M, E, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Owning per-file visitor state.
    visitor: &'s mut DirectWalkVisitor<'a, Pol, M, E>,
    /// Live read-only native syntax tree.
    tree: &'s T,
    /// Whether any admitted token-root clause has at least one token kind present in `tree`.
    check_tokens: Flag,
    /// Exact token-kind filter for active token-root clauses on this file.
    token_root_selection: TokenSelection,
    /// Compact flat list of admitted node-root clause IDs grouped by `KindBits`.
    active_node_clauses: Vec<ClauseId>,
    /// `(start, end)` range inside `active_node_clauses` per `KindBits` slot.
    active_kind_ranges: Vec<(u32, u32)>,
    /// Admitted wildcard node-root clauses (`kinds.is_empty()`).
    active_any_clauses: Vec<ClauseId>,
    /// Lazily populated line-start offsets shared across visits in this file.
    line_starts: Vec<usize>,
    /// Structurally matched hits collected during the single preorder pass.
    hits: Vec<StructuralHit<T::Node>>,
    /// Extra ancestor frames pushed only when descending into child/descendant edges.
    extra_ancestors: Vec<AncestorFrame<T::Node>>,
    /// Cached direct children of the currently visited node across clauses.
    root_children: Vec<T::Node>,
    /// Reusable binding-match scratch buffer (zero per-node allocation).
    scratch_matched: Vec<Vec<BoundSlot<T::Node>>>,
    /// Reusable direct-token buffer (zero per-node allocation).
    scratch_tokens: Vec<SyntaxToken>,
}

impl<'s, 'a, Pol, M, E, T> From<(&'s mut DirectWalkVisitor<'a, Pol, M, E>, &'s T)>
    for DirectTreeSession<'s, 'a, Pol, M, E, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    fn from((visitor, tree): (&'s mut DirectWalkVisitor<'a, Pol, M, E>, &'s T)) -> Self {
        let mut check_tokens = Flag::Lowered;
        let mut token_mask = KindMask::empty();
        let mut token_wildcard = Flag::Lowered;
        if visitor.has_admitted_token_roots == Flag::Raised {
            for (clause, &ok) in visitor.program.clauses.iter().zip(visitor.admitted) {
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
                        }
                    }
                }
            }
        }
        let token_root_selection = if token_wildcard == Flag::Raised {
            TokenSelection::All
        } else {
            TokenSelection::Only(token_mask)
        };

        let kind_count = visitor.program.by_kind.len();
        let mut active_node_clauses = Vec::new();
        let mut active_kind_ranges = Vec::with_capacity(kind_count);
        for bucket in &visitor.program.by_kind {
            let start = u32::try_from(active_node_clauses.len()).unwrap_or(u32::MAX);
            for &id in bucket {
                if visitor.admitted.get(id.0) == Some(&Flag::Raised) {
                    active_node_clauses.push(id);
                }
            }
            let end = u32::try_from(active_node_clauses.len()).unwrap_or(u32::MAX);
            active_kind_ranges.push((start, end));
        }
        let active_any_clauses: Vec<ClauseId> = visitor
            .program
            .any_kind_clauses
            .iter()
            .copied()
            .filter(|id| visitor.admitted.get(id.0) == Some(&Flag::Raised))
            .collect();

        Self {
            visitor,
            tree,
            check_tokens,
            token_root_selection,
            active_node_clauses,
            active_kind_ranges,
            active_any_clauses,
            line_starts: Vec::new(),
            hits: Vec::new(),
            extra_ancestors: Vec::new(),
            root_children: Vec::new(),
            scratch_matched: Vec::new(),
            scratch_tokens: Vec::new(),
        }
    }
}

impl<'a, Pol, M, E> WalkVisitorServicePort for DirectWalkVisitor<'a, Pol, M, E>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
{
    fn enter_directory(&mut self, _directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse(self.token_demand))
    }

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.diagnostics.push(span);
    }

    type Session<'s, T: SyntaxTreeServicePort + 's>
        = DirectTreeSession<'s, 'a, Pol, M, E, T>
    where
        Self: 's;
}

impl<Pol, M, E, T> Drop for DirectTreeSession<'_, '_, Pol, M, E, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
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
            Ok(published) => *self.visitor.results = published,
            Err(err) => *self.visitor.eval_status = Err(err),
        }
    }
}

impl<Pol, M, E, T> NodeVisitorServicePort<T::Node> for DirectTreeSession<'_, '_, Pol, M, E, T>
where
    Pol: PolicyServicePort,
    M: MatcherServicePort,
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    fn visit(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        ancestors: &[AncestorFrame<T::Node>],
        siblings: &[T::Node],
        sibling_index: Count,
        _preorder_id: PreorderId,
    ) -> Result<WalkAction, WalkError> {
        let program = self.visitor.program;
        let kind_idx = usize::from(u16::from(facts.kind));
        let (range_lo, range_hi) = self
            .active_kind_ranges
            .get(kind_idx)
            .copied()
            .unwrap_or((0, 0));
        let kind_clauses = self
            .active_node_clauses
            .get(usize::try_from(range_lo).unwrap_or(0)..usize::try_from(range_hi).unwrap_or(0))
            .unwrap_or(&[]);
        let any_clauses = &self.active_any_clauses;
        let check_tokens = self.check_tokens == Flag::Raised;
        let has_node_work = !kind_clauses.is_empty() || !any_clauses.is_empty();

        if has_node_work || check_tokens {
            self.extra_ancestors.clear();
            self.root_children.clear();
            let mut root_children_loaded = Flag::Lowered;
            let mut ctx = NodeContext {
                tree: self.tree,
                source: self.visitor.source,
                line_starts: &mut self.line_starts,
                base_ancestors: ancestors,
                extra_ancestors: &mut self.extra_ancestors,
                root_children: &mut self.root_children,
                root_children_loaded: &mut root_children_loaded,
                siblings,
                sibling_index,
            };
            if has_node_work {
                for &clause_id in kind_clauses.iter().chain(any_clauses.iter()) {
                    let clause = program.clauses.get(clause_id.0).ok_or(WalkError::Library)?;
                    self.scratch_matched.clear();
                    self.visitor.matcher.match_root(
                        &mut ctx,
                        node,
                        facts,
                        &clause.root,
                        &mut self.scratch_matched,
                    )?;
                    for bindings in self.scratch_matched.drain(..) {
                        self.hits.push(StructuralHit {
                            clause: clause_id,
                            bindings,
                        });
                    }
                }
            }
            if check_tokens {
                self.scratch_tokens.clear();
                self.tree
                    .tokens(node, self.token_root_selection, &mut self.scratch_tokens);
                let owner = AncestorFrame { node, facts };
                for &token in &self.scratch_tokens {
                    let tok_idx = usize::from(u16::from(token.kind));
                    let tok_clauses = program
                        .token_by_kind
                        .get(tok_idx)
                        .map_or(&[][..], Box::as_ref);
                    for &clause_id in tok_clauses.iter().chain(program.any_token_clauses.iter()) {
                        if self.visitor.admitted.get(clause_id.0) != Some(&Flag::Raised) {
                            continue;
                        }
                        let clause = program.clauses.get(clause_id.0).ok_or(WalkError::Library)?;
                        self.scratch_matched.clear();
                        self.visitor.matcher.match_token_root(
                            &mut ctx,
                            owner,
                            token,
                            &clause.root,
                            &mut self.scratch_matched,
                        )?;
                        for bindings in self.scratch_matched.drain(..) {
                            self.hits.push(StructuralHit {
                                clause: clause_id,
                                bindings,
                            });
                        }
                    }
                }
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
