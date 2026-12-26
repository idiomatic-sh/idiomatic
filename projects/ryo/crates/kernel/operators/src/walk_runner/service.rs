//! Profiled `WalkRunnerServicePort` implementation orchestrating pass execution, matching, and evaluation.

use super::concepts::walk_pass::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::concepts::walk_pass::types::WalkPassInput;
use super::interface::{
    WalkRunnerConsumerServicePort, WalkRunnerRawTreeServicePort, WalkRunnerServicePort,
};
use super::types::{ActiveDispatch, DiagnosticTarget, WalkPhase, WalkProfile, WalkRunInput};
use crate::direct_match::concepts::evaluator::interface::{
    EvaluatorServicePort, EvaluatorSessionServicePort as _,
};
use crate::direct_match::concepts::matcher::interface::{
    MatcherServicePort, MatcherSessionServicePort as _,
};
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache};
use crate::direct_match::concepts::screener::types::ExcludePlan;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchServicePort;
use crate::direct_match::concepts::vm_ir::schema::{SlotTarget, TokScope, VmOp};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, CompiledPolicy, DirectHit, DirectProgram, FileContext,
    FileScreenFlags, MatcherTiming, NodeIdentity, SourceBytes,
};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, KindMask, NodeFacts, NodeLookup, NodeOperator, OperatorTag,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    LineSpatialFilter, MatchElement, MatchExtent, MatchProperty, MatchValue,
};

#[inline]
fn tokens_dispatch(check_tokens: Flag) -> ActiveDispatch {
    if check_tokens == Flag::Raised {
        ActiveDispatch::TokenOnly
    } else {
        ActiveDispatch::ProfileOnly
    }
}

fn value_uses_op(val: &MatchValue) -> Flag {
    match val {
        MatchValue::Read(_, MatchProperty::Op)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..) => Flag::Raised,
        MatchValue::StripPrefix(inner, _)
        | MatchValue::StripSuffix(inner, _)
        | MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::CharLen(inner)
        | MatchValue::CountMatches(inner, _)
        | MatchValue::DistinctMatches(inner, _)
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner)
        | MatchValue::PriorCountInFile(inner)
        | MatchValue::CountInFile(inner) => value_uses_op(inner),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| value_uses_op(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if value_uses_op(a) == Flag::Raised {
                Flag::Raised
            } else {
                value_uses_op(b)
            }
        }
        _ => Flag::Lowered,
    }
}

fn is_syntax_independent_clause(clause: &CompiledClause) -> Flag {
    if !matches!(clause.line_spatial, LineSpatialFilter::Any) || !clause.anc_count_slots.is_empty()
    {
        return Flag::Lowered;
    }
    if !matches!(
        clause.policy,
        CompiledPolicy::Unconditional | CompiledPolicy::Comments(_)
    ) {
        return Flag::Lowered;
    }
    if matches!(
        clause.extent,
        MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
    ) {
        return Flag::Lowered;
    }
    if !clause.vm.ops.iter().all(|op| {
        matches!(
            op,
            VmOp::CaptureWhole { .. }
                | VmOp::CapturePattern { .. }
                | VmOp::CheckPrefix { .. }
                | VmOp::ExcludePrefix { .. }
                | VmOp::CheckSource { .. }
                | VmOp::CheckLine { .. }
                | VmOp::CheckRegex { .. }
                | VmOp::EndSub
                | VmOp::Emit
        ) || matches!(
            op,
            VmOp::DescendantAxis(d)
                if d.element == MatchElement::Token
                    && d.stops.is_empty()
                    && d.dyn_needle_slot == SlotTarget::Absent
        )
    }) {
        return Flag::Lowered;
    }
    let cond_ok = clause.conditions.iter().all(|c| {
        c.reads.is_empty()
            && value_uses_op(&c.condition.left) == Flag::Lowered
            && value_uses_op(&c.condition.right) == Flag::Lowered
    });
    let or_ok = clause.or_groups.iter().all(|og| {
        og.0.iter().all(|br| {
            br.iter().all(|c| {
                c.reads.is_empty()
                    && value_uses_op(&c.condition.left) == Flag::Lowered
                    && value_uses_op(&c.condition.right) == Flag::Lowered
            })
        })
    });
    if cond_ok && or_ok {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn collect_line_tokens(source: SourceBytes<'_>) -> Vec<SyntaxToken> {
    let mut out = Vec::new();
    let bytes = source.0;
    let push_line = |out: &mut Vec<SyntaxToken>, lo: Count, hi: Count| {
        out.push(SyntaxToken {
            kind: KindBits(0),
            field: FieldCode(0),
            significance: TokenSignificance::Significant,
            span: ByteSpan {
                start: Offset(u32::try_from(lo.0).unwrap_or(u32::MAX)),
                end: Offset(u32::try_from(hi.0).unwrap_or(u32::MAX)),
            },
        });
    };
    let (mut line_start, mut i) = (0_usize, 0_usize);
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes) {
        if pos < i {
            continue;
        }
        push_line(&mut out, Count(line_start), Count(pos));
        i = if bytes[pos] == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
        line_start = i;
    }
    if line_start < bytes.len() || out.is_empty() {
        push_line(&mut out, Count(line_start), Count(bytes.len()));
    }
    out
}

pub(super) struct RawSourcePreorderReader<'a, Tree, V> {
    tree: &'a Tree,
    visitor: &'a mut V,
}

impl<'a, Tree, V> RawSourcePreorderReader<'a, Tree, V> {
    pub(super) fn with(tree: &'a Tree, visitor: &'a mut V) -> Self {
        Self { tree, visitor }
    }
}

impl<'a, Tree, V> From<(&'a Tree, &'a mut V)> for RawSourcePreorderReader<'a, Tree, V> {
    fn from((tree, visitor): (&'a Tree, &'a mut V)) -> Self {
        Self::with(tree, visitor)
    }
}

impl<Owner: WalkRunnerServicePort, V> PreorderWalkServicePort
    for RawSourcePreorderReader<'_, RawSourceReader<'_, Owner>, V>
{
    fn run(self) -> Result<(), WalkError> {
        debug_assert_ne!(std::ptr::from_ref(self.tree).addr(), 0, "valid raw tree");
        debug_assert_ne!(std::ptr::from_ref(self.visitor).addr(), 0, "valid visitor");
        Ok(())
    }
}

pub(super) struct RawSourceReader<'a, Owner> {
    owner: &'a Owner,
    len: Offset,
}

impl<'a, Owner> RawSourceReader<'a, Owner> {
    pub(super) fn with(owner: &'a Owner, len: Offset) -> Self {
        Self { owner, len }
    }
}

impl<'a, Owner> From<(&'a Owner, Offset)> for RawSourceReader<'a, Owner> {
    fn from((owner, len): (&'a Owner, Offset)) -> Self {
        Self::with(owner, len)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
> WalkRunnerRawTreeServicePort for RawSourceReader<'_, WalkRunnerService<P, M, Td, E, I>>
{
}

impl<Owner: WalkRunnerServicePort> SyntaxTreeServicePort for RawSourceReader<'_, Owner> {
    type Node = ();
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = RawSourcePreorderReader<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        debug_assert_ne!(std::ptr::from_ref(self.owner).addr(), 0, "valid owner");
    }

    fn node(&self, (): Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(0),
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: ByteSpan { start: Offset(0), end: self.len },
        }
    }

    fn is_leaf(&self, (): Self::Node) -> Flag { Flag::Raised }
    fn sibling_edges(&self, (): Self::Node) -> SiblingEdges { SiblingEdges::Neither }
    fn operator(&self, (): Self::Node) -> NodeOperator { NodeOperator::Absent }
    fn children(&self, (): Self::Node, out: &mut Vec<Self::Node>) { out.reserve(0); }

    fn field_children(&self, (): Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        debug_assert!(u16::from(field) <= u16::MAX, "valid field code");
        out.reserve(0);
    }

    fn field_child(&self, (): Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        debug_assert!(u16::from(field) <= u16::MAX, "valid field code");
        FieldChild::Absent
    }

    fn tokens(&self, (): Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let toks = self.owner.rejected_tokens();
        match selection {
            TokenSelection::All => out.extend_from_slice(toks),
            TokenSelection::SignificantOnly => out.extend(
                toks.iter().copied().filter(|t| t.significance == TokenSignificance::Significant),
            ),
            TokenSelection::Only(mask) => {
                out.extend(toks.iter().copied().filter(|t| mask[t.kind] == Flag::Raised));
            }
        }
    }

    fn fact(&self, (): Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        debug_assert_ne!(size_of_val(&property), 0, "valid property");
        Err(WalkError::Unsupported)
    }

    fn token_fact(
        &self,
        (): Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        debug_assert!(u32::from(token.span.start) <= u32::from(token.span.end), "ordered span");
        debug_assert_ne!(size_of_val(&property), 0, "valid property");
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) { out.reserve(0); }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.owner.rejected_tokens().iter().any(|t| t.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn comments(&self) -> &[RawComment] { &[] }
    fn logical_line_end(&self, offset: Offset) -> Offset { offset }
    fn annotation_kind(&self) -> AnnotationKind { AnnotationKind::Absent }
    fn flow_region(&self, (): Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(
        &self,
        (): Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        if track_ancestors == Flag::Raised {
            ancestors.reserve(0);
        }
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => NodeLookup::Absent,
        }
    }
}

fn merge_kind_mask(dst: &mut KindMask, src: &KindMask) {
    for (wi, &word) in src.as_ref().iter().enumerate() {
        let mut bits = word;
        while bits != 0 {
            let bit = usize::try_from(bits.trailing_zeros()).unwrap_or(0);
            if let Ok(code) = u16::try_from((wi << 6_u32) | bit) {
                dst.extend([KindBits(code)]);
            }
            bits &= bits - 1;
        }
    }
}

fn rejected_token_selection(program: &DirectProgram) -> TokenSelection {
    let mut any = Flag::Lowered;
    let mut all = Flag::Lowered;
    let mut sig = Flag::Lowered;
    let mut mask = KindMask::default();
    for &cid in &program.file_clauses {
        let clause = &program.clauses[cid.0];
        if is_syntax_independent_clause(clause) == Flag::Lowered {
            continue;
        }
        for op in &clause.vm.ops {
            if let VmOp::DescendantAxis(d) = op {
                any = Flag::Raised;
                match &d.tok_scope {
                    TokScope::All => all = Flag::Raised,
                    TokScope::SignificantOnly => sig = Flag::Raised,
                    TokScope::Filtered(m) => merge_kind_mask(&mut mask, m),
                }
            }
        }
    }
    if any == Flag::Lowered {
        TokenSelection::Only(KindMask::default())
    } else if all == Flag::Raised {
        TokenSelection::All
    } else if sig == Flag::Raised {
        TokenSelection::SignificantOnly
    } else {
        TokenSelection::Only(mask)
    }
}

pub(super) struct WalkRunnerService<P, M, Td, E, I> {
    pass: P,
    matcher: M,
    trie_dispatch: Td,
    evaluator: E,
    instruments: I,
    rejected_tokens: Vec<SyntaxToken>,
}

impl<P, M, Td, E, I> WalkRunnerService<P, M, Td, E, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    pub(super) const fn new(
        pass: P,
        matcher: M,
        trie_dispatch: Td,
        evaluator: E,
        instruments: I,
    ) -> Self {
        Self {
            pass,
            matcher,
            trie_dispatch,
            evaluator,
            instruments,
            rejected_tokens: Vec::new(),
        }
    }
}

impl<P, M, Td, E, I> WalkRunnerServicePort for WalkRunnerService<P, M, Td, E, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    type Consumer<'a>
        = WalkRunnerReader<'a, Self>
    where
        Self: 'a;

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = WalkRunnerTreeReader<'a, Self, T>
    where
        Self: 'a;

    type RawTree<'a>
        = RawSourceReader<'a, Self>
    where
        Self: 'a;

    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.rejected_tokens.clear();
        self.instruments.measure(PointName::from(module_path!()), || {
            self.pass.screen_file(program, file, src)
        })
    }

    fn file_flags(&self) -> FileScreenFlags {
        self.pass.file_flags()
    }

    fn rejected_tokens(&self) -> &[SyntaxToken] {
        &self.rejected_tokens
    }

    fn run_rejected(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if program.file_clauses.is_empty() && program.line_clauses.is_empty() {
            return Ok(Vec::new());
        }
        let active_files: Vec<ClauseId> = program
            .file_clauses
            .iter()
            .copied()
            .filter(|&cid| {
                let c = &program.clauses[cid.0];
                is_syntax_independent_clause(c) == Flag::Raised
                    && self
                        .evaluator
                        .file_guards_hold(&c.file_guards, &c.file_or_groups, file)
                        == Flag::Raised
            })
            .collect();
        let active_lines: Vec<ClauseId> = program
            .line_clauses
            .iter()
            .copied()
            .filter(|&cid| {
                let c = &program.clauses[cid.0];
                is_syntax_independent_clause(c) == Flag::Raised
                    && self
                        .evaluator
                        .file_guards_hold(&c.file_guards, &c.file_or_groups, file)
                        == Flag::Raised
            })
            .collect();
        if active_files.is_empty() && active_lines.is_empty() {
            return Ok(Vec::new());
        }
        let len = Offset(u32::try_from(src.0.len()).map_err(|_| WalkError::Library)?);
        let tree = Self::RawTree::from((&*self, len));
        let root_facts = tree.node(());
        let mut matcher = M::Session::from((&self.matcher, &tree));
        let mut line_starts = Vec::new();
        let mut extra_anc = Vec::new();
        let mut hits = Vec::new();
        if !active_files.is_empty() {
            matcher.begin_node((), RootTokenCache::Direct);
            for cid in active_files {
                let mut step = NodeStep {
                    source: src,
                    base_ancestors: &[],
                    extra_ancestors: &mut extra_anc,
                    line_starts: &mut line_starts,
                    line_tokens: &[],
                    timing: MatcherTiming::Unobserved,
                };
                matcher.match_root(&mut step, cid, (), root_facts, &program.clauses[cid.0], &mut hits)?;
            }
        }
        if !active_lines.is_empty() {
            let owner = AncestorFrame {
                node: (),
                facts: root_facts,
            };
            let line_tokens = collect_line_tokens(src);
            for (line_idx, &tok) in line_tokens.iter().enumerate() {
                for &cid in &active_lines {
                    let mut step = NodeStep {
                        source: src,
                        base_ancestors: &[],
                        extra_ancestors: &mut extra_anc,
                        line_starts: &mut line_starts,
                        line_tokens: &line_tokens,
                        timing: MatcherTiming::Unobserved,
                    };
                    matcher.match_token_root(
                        &mut step,
                        cid,
                        owner,
                        tok,
                        Count(line_idx),
                        &program.clauses[cid.0],
                        &mut hits,
                    )?;
                }
            }
        }
        if hits.is_empty() {
            return Ok(Vec::new());
        }
        let eval_session = E::Session::from((&self.evaluator, &tree));
        eval_session.evaluate(program, file, src, hits)
    }
}

/// Per-file `TreeConsumerServicePort` reader borrowing a generic `WalkRunnerServicePort` and `WalkRunInput`.
pub(super) struct WalkRunnerReader<'a, Owner> {
    owner: &'a mut Owner,
    input: WalkRunInput<'a>,
}

impl<'a, Owner> WalkRunnerReader<'a, Owner> {
    pub(super) fn with(owner: &'a mut Owner, input: WalkRunInput<'a>) -> Self {
        Self { owner, input }
    }
}

impl<'a, Owner> From<(&'a mut Owner, WalkRunInput<'a>)> for WalkRunnerReader<'a, Owner> {
    fn from((owner, input): (&'a mut Owner, WalkRunInput<'a>)) -> Self {
        Self::with(owner, input)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
> WalkRunnerConsumerServicePort for WalkRunnerReader<'_, WalkRunnerService<P, M, Td, E, I>>
{
}

impl<Owner: WalkRunnerServicePort> TreeConsumerServicePort for WalkRunnerReader<'_, Owner> {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, sp: ByteSpan) {
        if let DiagnosticTarget::Collect(out) = &mut self.input.diagnostics {
            out.push(sp);
        }
    }

    type Walk<'s, T: SyntaxTreeServicePort + 's>
        = WalkRunnerWalkReader<'s, Self, T>
    where
        Self: 's;
}

/// Lightweight per-tree reader forwarding `TreeWalkServicePort::run` to `Owner::Walk`.
pub(super) struct WalkRunnerWalkReader<'s, Consumer, T> {
    consumer: &'s mut Consumer,
    tree: &'s T,
}

impl<'s, Consumer, T> WalkRunnerWalkReader<'s, Consumer, T> {
    pub(super) fn with(consumer: &'s mut Consumer, tree: &'s T) -> Self {
        Self { consumer, tree }
    }
}

impl<'s, Consumer, T> From<(&'s mut Consumer, &'s T)> for WalkRunnerWalkReader<'s, Consumer, T> {
    fn from((consumer, tree): (&'s mut Consumer, &'s T)) -> Self {
        Self::with(consumer, tree)
    }
}

impl<Owner: WalkRunnerServicePort, T: SyntaxTreeServicePort> TreeWalkServicePort
    for WalkRunnerWalkReader<'_, WalkRunnerReader<'_, Owner>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let input = WalkRunInput {
            program: self.consumer.input.program,
            file: self.consumer.input.file,
            source: self.consumer.input.source,
            results: self.consumer.input.results,
            profile: match &mut self.consumer.input.profile {
                WalkProfile::Quiet => WalkProfile::Quiet,
                WalkProfile::Profiled(p) => WalkProfile::Profiled(p),
            },
            diagnostics: match &mut self.consumer.input.diagnostics {
                DiagnosticTarget::Ignore => DiagnosticTarget::Ignore,
                DiagnosticTarget::Collect(d) => DiagnosticTarget::Collect(d),
            },
        };
        let mut walk = Owner::Walk::from((self.consumer.owner, self.tree, input));
        walk.run()
    }
}

/// Per-file tree walk reader orchestrating emit/exclude passes and post-structural evaluation.
pub(super) struct WalkRunnerTreeReader<'a, Owner, T> {
    owner: &'a mut Owner,
    tree: &'a T,
    input: WalkRunInput<'a>,
}

impl<'a, Owner, T> WalkRunnerTreeReader<'a, Owner, T> {
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T, input: WalkRunInput<'a>) -> Self {
        Self { owner, tree, input }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T, WalkRunInput<'a>)>
    for WalkRunnerTreeReader<'a, Owner, T>
{
    fn from((owner, tree, input): (&'a mut Owner, &'a T, WalkRunInput<'a>)) -> Self {
        Self::with(owner, tree, input)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> TreeWalkServicePort for WalkRunnerTreeReader<'_, WalkRunnerService<P, M, Td, E, I>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let program = self.input.program;
        let root = self.tree.root();
        if self.tree.node(root).kind == KindBits(u16::MAX) {
            self.owner.rejected_tokens.clear();
            let selection = rejected_token_selection(program);
            if !matches!(selection, TokenSelection::Only(m) if m == KindMask::default()) {
                self.tree.tokens(root, selection, &mut self.owner.rejected_tokens);
            }
            return Ok(());
        }
        let source = self.input.source;
        let mut emit_hits = {
            self.owner.trie_dispatch.reset_file(Count(program.clauses.len()));
            let mut matcher = M::Session::from((&self.owner.matcher, self.tree));
            let mut trie_dispatch = Td::Session::from((&mut self.owner.trie_dispatch, self.tree));
            let mut pass = P::Session::from((
                &mut self.owner.pass,
                self.tree,
                &mut matcher,
                &mut trie_dispatch,
                WalkPassInput { program, source, profile: &mut self.input.profile },
            ));
            let token_plan = pass.prepare_emit(program);
            pass.execute_pass(
                WalkPhase::Emit,
                token_plan.selection,
                tokens_dispatch(token_plan.check_tokens),
            )?
        };
        if let DiagnosticTarget::Collect(out) = &mut self.input.diagnostics {
            self.tree.semantic_diagnostics(out);
        }
        if emit_hits.is_empty() {
            return Ok(());
        }
        let audit_pre_exclude = if !program.base_admit.exclude_deltas.is_empty()
            && emit_hits.iter().any(|h| {
                matches!(program.clauses[h.clause.0].policy, CompiledPolicy::AuditComments(_))
            }) {
            let probe: Vec<DirectHit> = emit_hits
                .iter()
                .map(|h| DirectHit {
                    rule: program.clauses[h.clause.0].rule,
                    id: NodeIdentity { start: Offset(0), end: Offset(0), kind: KindBits(0) },
                    start: Offset(0),
                    end: Offset(0),
                })
                .collect();
            if self.owner.pass.mark_hit_rules(program, &probe) == Flag::Raised {
                self.owner.trie_dispatch.reset_file(Count(program.clauses.len()));
                let mut ex_matcher = M::Session::from((&self.owner.matcher, self.tree));
                let mut ex_trie = Td::Session::from((&mut self.owner.trie_dispatch, self.tree));
                let mut ex_pass = P::Session::from((
                    &mut self.owner.pass,
                    self.tree,
                    &mut ex_matcher,
                    &mut ex_trie,
                    WalkPassInput { program, source, profile: &mut self.input.profile },
                ));
                if let ExcludePlan::Active(ex) = ex_pass.prepare_exclude(program) {
                    emit_hits.extend(ex_pass.execute_pass(
                        WalkPhase::Exclude,
                        ex.selection,
                        tokens_dispatch(ex.check_tokens),
                    )?);
                }
            }
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut published = {
            let eval_session = E::Session::from((&self.owner.evaluator, self.tree));
            eval_session.evaluate(program, self.input.file, source, emit_hits)?
        };
        if audit_pre_exclude == Flag::Lowered
            && !published.is_empty()
            && !program.base_admit.exclude_deltas.is_empty()
            && self.owner.pass.mark_hit_rules(program, &published) == Flag::Raised
        {
            let ex_hits = {
                self.owner.trie_dispatch.reset_file(Count(program.clauses.len()));
                let mut ex_matcher = M::Session::from((&self.owner.matcher, self.tree));
                let mut ex_trie = Td::Session::from((&mut self.owner.trie_dispatch, self.tree));
                let mut ex_pass = P::Session::from((
                    &mut self.owner.pass,
                    self.tree,
                    &mut ex_matcher,
                    &mut ex_trie,
                    WalkPassInput { program, source, profile: &mut self.input.profile },
                ));
                match ex_pass.prepare_exclude(program) {
                    ExcludePlan::Inactive => Vec::new(),
                    ExcludePlan::Active(ex) => ex_pass.execute_pass(
                        WalkPhase::Exclude,
                        ex.selection,
                        tokens_dispatch(ex.check_tokens),
                    )?,
                }
            };
            if !ex_hits.is_empty() {
                let ex_eval = E::Session::from((&self.owner.evaluator, self.tree));
                ex_eval.apply_exclusions(program, self.input.file, source, ex_hits, &mut published)?;
            }
        }
        *self.input.results = published;
        Ok(())
    }
}
