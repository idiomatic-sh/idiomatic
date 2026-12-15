//! Multi-hop 2-source `Select` compilation (register unification, sibling joins, and probed semijoins).
use super::interface::PrefixJoinsServicePort;
use super::schema::{InnerJoinInputs, PairSelectCtx};
use crate::compare::types::{Comparator, Scalar};
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::concepts::predicate_terms::interface::PredicateTermsServicePort as _;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, CompiledExpr, PrefixColMap, PrefixCompiler, RegState,
};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    ChildCountIdx, ChildCountSpec, ExistentialCheck, PatternGuard, PrefixDedup,
    PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_fields::service::TextBucketSink;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_patterns::schema::Conjunct;
use crate::prepare::concepts::prefix_patterns::schema::ResolvedInputChain;
use crate::prepare::concepts::prefix_patterns::service as prefix_patterns;
use crate::prepare::concepts::prefix_predicates::service as prefix_predicates;
use crate::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use crate::prepare::concepts::prefix_semijoins::schema::ProbedJoinSpec;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Raw register slot ordinal spanning `left` (`0..left_regs`) followed by `right`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RawRegIdx(usize);

/// Pair of raw register indices unified by a cross-source `Id == Id` join predicate.
#[derive(Clone, Copy)]
struct RawRegPair {
    /// Raw register index on the left source (`0..left_reg_count`).
    left: RawRegIdx,
    /// Raw register index on the right source (`left_reg_count..`).
    right: RawRegIdx,
}

/// Dense register assignment produced by union-find unification of two chains.
struct UnifiedRegs {
    /// Merged registers (`1..=MAX_PATTERN_REGS`).
    regs: Vec<RegState>,
    /// Map from raw index (`0..total_raw`) to dense [`PrefixReg`].
    raw_to_dense: [PrefixReg; MAX_PATTERN_REGS * 2],
}

/// Initialize `count` disjoint union-find parent pointers.
fn uf_init(count: Count) -> [RawRegIdx; MAX_PATTERN_REGS * 2] {
    let mut parent = [RawRegIdx(0); MAX_PATTERN_REGS * 2];
    for (idx, slot) in parent.iter_mut().enumerate().take(usize::from(count)) {
        *slot = RawRegIdx(idx);
    }
    parent
}

/// Find canonical representative of `node` in union-find `parent`.
fn uf_find(parent: &[RawRegIdx; MAX_PATTERN_REGS * 2], mut node: RawRegIdx) -> RawRegIdx {
    while let Some(&par) = parent.get(node.0)
        && par != node
    {
        node = par;
    }
    node
}

/// Merge disjoint sets containing `lhs` and `rhs` in union-find `parent`.
fn uf_union(parent: &mut [RawRegIdx; MAX_PATTERN_REGS * 2], lhs: RawRegIdx, rhs: RawRegIdx) {
    let rep_l = uf_find(parent, lhs);
    let rep_r = uf_find(parent, rhs);
    if rep_l != rep_r {
        let (lo, hi) = if rep_l.0 < rep_r.0 {
            (rep_l, rep_r)
        } else {
            (rep_r, rep_l)
        };
        if let Some(slot) = parent.get_mut(hi.0) {
            *slot = lo;
        }
    }
}

/// Extract a cross-source `Id == Id` equality between `left` (`0..left_reg_count`) and `right`.
fn extract_cross_id_eq(
    l_expr: &Scalar,
    r_expr: &Scalar,
    left_cols: &[PrefixOutCol],
    right_cols: &[PrefixOutCol],
    left_reg_count: Count,
) -> Option<RawRegPair> {
    let base = usize::from(left_reg_count);
    let left_map = PrefixColMap::Side {
        source: SourceOrdinal::from(0_usize),
        cols: left_cols,
    };
    let right_map = PrefixColMap::Side {
        source: SourceOrdinal::from(1_usize),
        cols: right_cols,
    };
    match (
        prefix_patterns::resolve_out_col(l_expr, left_map),
        prefix_patterns::resolve_out_col(r_expr, right_map),
    ) {
        (
            Some(PrefixOutCol::Tree(lr, PrefixPhysicalCol::Id)),
            Some(PrefixOutCol::Tree(rr, PrefixPhysicalCol::Id)),
        ) => Some(RawRegPair {
            left: RawRegIdx(usize::from(lr.0)),
            right: RawRegIdx(base + usize::from(rr.0)),
        }),
        _ => match (
            prefix_patterns::resolve_out_col(r_expr, left_map),
            prefix_patterns::resolve_out_col(l_expr, right_map),
        ) {
            (
                Some(PrefixOutCol::Tree(lr, PrefixPhysicalCol::Id)),
                Some(PrefixOutCol::Tree(rr, PrefixPhysicalCol::Id)),
            ) => Some(RawRegPair {
                left: RawRegIdx(usize::from(lr.0)),
                right: RawRegIdx(base + usize::from(rr.0)),
            }),
            _ => None,
        },
    }
}

/// Offset all register IDs in `link` by `offset` (`left_reg_count`).
fn offset_link(link: &ChainLink, offset: Count) -> Option<ChainLink> {
    let shift = |reg: PrefixReg| -> Option<PrefixReg> {
        let sum = usize::from(reg.0).checked_add(usize::from(offset))?;
        let Ok(raw) = u8::try_from(sum) else {
            return None;
        };
        Some(PrefixReg(raw))
    };
    Some(match link {
        ChainLink::ParentChild { parent, child } => ChainLink::ParentChild {
            parent: shift(*parent)?,
            child: shift(*child)?,
        },
        ChainLink::Axis {
            from,
            related,
            direction,
            domain,
            exists,
        } => ChainLink::Axis {
            from: shift(*from)?,
            related: shift(*related)?,
            direction: *direction,
            domain: domain.clone(),
            exists: *exists,
        },
    })
}

/// Look up a dense register in `raw_to_dense` without panicking.
fn map_raw_reg(
    raw_to_dense: [PrefixReg; MAX_PATTERN_REGS * 2],
    offset: Count,
    reg: PrefixReg,
) -> Option<PrefixReg> {
    raw_to_dense
        .get(usize::from(offset) + usize::from(reg.0))
        .copied()
}

/// Remap a [`PatternGuard`] through `raw_to_dense` and shift `ChildCountIdx` by `count_offset`.
fn remap_guard(
    guard: PatternGuard,
    raw_to_dense: [PrefixReg; MAX_PATTERN_REGS * 2],
    offset: Count,
    count_offset: Count,
) -> Option<PatternGuard> {
    Some(match guard {
        PatternGuard::RegNe(lhs, rhs) => {
            let mapped_l = map_raw_reg(raw_to_dense, offset, lhs)?;
            let mapped_r = map_raw_reg(raw_to_dense, offset, rhs)?;
            PatternGuard::RegNe(mapped_l.min(mapped_r), mapped_l.max(mapped_r))
        }
        PatternGuard::OrdinalCmp(lhs, rhs, op) => PatternGuard::OrdinalCmp(
            map_raw_reg(raw_to_dense, offset, lhs)?,
            map_raw_reg(raw_to_dense, offset, rhs)?,
            op,
        ),
        PatternGuard::OrdinalLit(reg, op, lit) => {
            PatternGuard::OrdinalLit(map_raw_reg(raw_to_dense, offset, reg)?, op, lit)
        }
        PatternGuard::ChildCountLit(reg, idx, op, lit) => {
            let shifted = usize::from(idx.0).checked_add(usize::from(count_offset))?;
            let Ok(raw_idx) = u8::try_from(shifted) else {
                return None;
            };
            PatternGuard::ChildCountLit(
                map_raw_reg(raw_to_dense, offset, reg)?,
                ChildCountIdx(raw_idx),
                op,
                lit,
            )
        }
    })
}

/// Remap a [`PrefixOutCol`] through `raw_to_dense` and shift `ChildCountIdx` by `count_offset`.
fn remap_out_col(
    col: PrefixOutCol,
    raw_to_dense: [PrefixReg; MAX_PATTERN_REGS * 2],
    offset: Count,
    count_offset: Count,
) -> Option<PrefixOutCol> {
    Some(match col {
        PrefixOutCol::Tree(reg, phys) => {
            PrefixOutCol::Tree(map_raw_reg(raw_to_dense, offset, reg)?, phys)
        }
        PrefixOutCol::ChildCount(reg, idx) => {
            let shifted = usize::from(idx.0).checked_add(usize::from(count_offset))?;
            let Ok(raw_idx) = u8::try_from(shifted) else {
                return None;
            };
            PrefixOutCol::ChildCount(
                map_raw_reg(raw_to_dense, offset, reg)?,
                ChildCountIdx(raw_idx),
            )
        }
        other @ (PrefixOutCol::Const(..) | PrefixOutCol::ConstText(_)) => other,
    })
}

/// Unify duplicate parents of identical children across `raw_links` and build dense merged registers.
fn build_unified_regs(
    left: &ChainState,
    right: &ChainState,
    raw_links: &[ChainLink],
    uf: &mut [RawRegIdx; MAX_PATTERN_REGS * 2],
) -> Option<UnifiedRegs> {
    let mut unified_parent = true;
    while unified_parent {
        unified_parent = false;
        for first_idx in 0..raw_links.len() {
            for second_idx in (first_idx + 1)..raw_links.len() {
                if let (
                    Some(ChainLink::ParentChild {
                        parent: p1,
                        child: c1,
                    }),
                    Some(ChainLink::ParentChild {
                        parent: p2,
                        child: c2,
                    }),
                ) = (raw_links.get(first_idx), raw_links.get(second_idx))
                    && uf_find(uf, RawRegIdx(usize::from(c1.0)))
                        == uf_find(uf, RawRegIdx(usize::from(c2.0)))
                    && uf_find(uf, RawRegIdx(usize::from(p1.0)))
                        != uf_find(uf, RawRegIdx(usize::from(p2.0)))
                {
                    uf_union(
                        uf,
                        RawRegIdx(usize::from(p1.0)),
                        RawRegIdx(usize::from(p2.0)),
                    );
                    unified_parent = true;
                }
            }
        }
    }

    let left_len = left.regs.len();
    let total_raw = left_len + right.regs.len();
    let mut rep_to_dense = [u8::MAX; MAX_PATTERN_REGS * 2];
    let mut merged_regs: Vec<RegState> = Vec::with_capacity(MAX_PATTERN_REGS);
    let mut raw_to_dense = [PrefixReg(0); MAX_PATTERN_REGS * 2];
    for (raw_idx, out_slot) in raw_to_dense.iter_mut().enumerate().take(total_raw) {
        let rep = uf_find(uf, RawRegIdx(raw_idx));
        let rep_entry = rep_to_dense.get_mut(rep.0)?;
        let dense = if *rep_entry == u8::MAX {
            if merged_regs.len() >= MAX_PATTERN_REGS {
                return None;
            }
            let Ok(id) = u8::try_from(merged_regs.len()) else {
                return None;
            };
            *rep_entry = id;
            merged_regs.push(RegState {
                expr: CompiledExpr::True,
                field: prefix_fields::field_always(),
                must_have_parent: Presence::Absent,
                reads_base_text: Presence::Absent,
                unfiltered_text_source: Presence::Absent,
            });
            id
        } else {
            *rep_entry
        };
        *out_slot = PrefixReg(dense);
        let src_reg = if raw_idx < left_len {
            left.regs.get(raw_idx)?
        } else {
            right.regs.get(raw_idx - left_len)?
        };
        let dst = merged_regs.get_mut(usize::from(dense))?;
        dst.expr =
            prefix_predicates::and_expr(dst.expr.clone(), src_reg.expr.clone(), Presence::Absent);
        dst.field = prefix_fields::and_field(dst.field.clone(), src_reg.field.clone());
        if prefix_fields::field_is_false(&dst.field) == Presence::Present {
            return None;
        }
        if src_reg.must_have_parent == Presence::Present {
            dst.must_have_parent = Presence::Present;
        }
        if src_reg.reads_base_text == Presence::Present {
            dst.reads_base_text = Presence::Present;
        }
    }
    Some(UnifiedRegs {
        regs: merged_regs,
        raw_to_dense,
    })
}

/// Remapped structural collections for a unified two-source pattern.
struct RemappedParts {
    /// Deduplicated structural parent/child and axis links.
    links: Vec<ChainLink>,
    /// Remapped pairwise and ordinal guards.
    guards: Vec<PatternGuard>,
    /// Remapped existential witness checks.
    checks: Vec<ExistentialCheck>,
    /// Merged direct child-count specifications (`left` followed by `right`).
    child_counts: Vec<ChildCountSpec>,
}

/// Remap links, guards, and checks of `left` and `right` onto dense register IDs.
fn remap_structural_parts(
    left: &ChainState,
    right: &ChainState,
    raw_links: Vec<ChainLink>,
    raw_to_dense: [PrefixReg; MAX_PATTERN_REGS * 2],
) -> Option<RemappedParts> {
    let left_reg_count = Count::from(left.regs.len());
    let zero = Count::from(0_usize);
    let mut links: Vec<ChainLink> = Vec::with_capacity(raw_links.len());
    for link in raw_links {
        let mapped = match link {
            ChainLink::ParentChild { parent, child } => {
                let par = map_raw_reg(raw_to_dense, zero, parent)?;
                let chd = map_raw_reg(raw_to_dense, zero, child)?;
                if par == chd {
                    return None;
                }
                ChainLink::ParentChild {
                    parent: par,
                    child: chd,
                }
            }
            ChainLink::Axis {
                from,
                related,
                direction,
                domain,
                exists,
            } => ChainLink::Axis {
                from: map_raw_reg(raw_to_dense, zero, from)?,
                related: map_raw_reg(raw_to_dense, zero, related)?,
                direction,
                domain,
                exists,
            },
        };
        if !links.contains(&mapped) {
            links.push(mapped);
        }
    }

    let left_count_len = Count::from(left.child_counts.len());
    let mut guards: Vec<PatternGuard> = Vec::with_capacity(left.guards.len() + right.guards.len());
    for &guard in &left.guards {
        guards.push(remap_guard(guard, raw_to_dense, zero, zero)?);
    }
    for &guard in &right.guards {
        guards.push(remap_guard(
            guard,
            raw_to_dense,
            left_reg_count,
            left_count_len,
        )?);
    }
    for guard in &guards {
        if let PatternGuard::RegNe(lhs, rhs) = *guard
            && lhs == rhs
        {
            return None;
        }
    }

    let mut checks: Vec<ExistentialCheck> =
        Vec::with_capacity(left.checks.len() + right.checks.len());
    for check in &left.checks {
        let mut remapped = check.clone();
        remapped.host = map_raw_reg(raw_to_dense, zero, remapped.host)?;
        checks.push(remapped);
    }
    for check in &right.checks {
        let mut remapped = check.clone();
        remapped.host = map_raw_reg(raw_to_dense, left_reg_count, remapped.host)?;
        checks.push(remapped);
    }
    let mut child_counts: Vec<ChildCountSpec> =
        Vec::with_capacity(left.child_counts.len() + right.child_counts.len());
    child_counts.extend(left.child_counts.iter().cloned());
    child_counts.extend(right.child_counts.iter().cloned());
    if u8::try_from(child_counts.len()).is_err() {
        return None;
    }
    Some(RemappedParts {
        links,
        guards,
        checks,
        child_counts,
    })
}

/// Project output columns of an inner 2-source `Select` join through `pair_map`.
fn project_pair_outputs(
    selection: &Selection,
    pair_map: PrefixColMap<'_>,
) -> Option<Box<[PrefixOutCol]>> {
    let mut output_cols = Vec::with_capacity(selection.values.len());
    for value in &selection.values {
        match value {
            Scalar::Column(src, col, _) => {
                output_cols.push(prefix_predicates::resolve_col_map(pair_map, *src, *col)?);
            }
            Scalar::Value(kind, word) => output_cols.push(PrefixOutCol::Const(*kind, *word)),
            Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => return None,
        }
    }
    Some(output_cols.into_boxed_slice())
}

/// Collect upstream text-validation buckets for both non-direct inputs of an inner join.
/// (`resolve_input_chain` already marks any unfiltered base-text source as non-direct.)
fn collect_inner_upstream_buckets(inputs: &InnerJoinInputs<'_>, merged: &mut ChainState) {
    if inputs.left_direct == Presence::Absent {
        prefix_fields::collect_chain_text_buckets(
            inputs.left,
            &mut TextBucketSink {
                kinds: &mut merged.upstream_text_kinds,
                fields: &mut merged.upstream_text_fields,
                all_spans: &mut merged.upstream_all_spans,
            },
        );
    }
    if inputs.right_direct == Presence::Absent {
        prefix_fields::collect_chain_text_buckets(
            inputs.right,
            &mut TextBucketSink {
                kinds: &mut merged.upstream_text_kinds,
                fields: &mut merged.upstream_text_fields,
                all_spans: &mut merged.upstream_all_spans,
            },
        );
    }
}

/// Resolve and merge a pair of syntax chains.
pub(super) struct PrefixJoinsService<I, P, S> {
    /// Recorder selected for this preparation.
    instruments: I,
    /// Resolve input chains and apply scalar conjuncts.
    patterns: P,
    /// Attach a probed chain to its retained input.
    semijoins: S,
}

impl<I: Instruments, P: PrefixPatternsServicePort, S: PrefixSemijoinsServicePort>
    PrefixJoinsService<I, P, S>
{
    /// Bind the worker dependencies for one compilation.
    pub(super) const fn new(instruments: I, patterns: P, semijoins: S) -> Self {
        Self {
            instruments,
            patterns,
            semijoins,
        }
    }
    /// Finish compiling an inner 2-source `Select` join via register unification.
    fn compile_inner_join_pair(
        &self,
        inputs: &InnerJoinInputs<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState> {
        let (left, right) = (inputs.left, inputs.right);
        let left_reg_count = Count::from(left.regs.len());
        let total_raw = left.regs.len() + right.regs.len();
        if total_raw > MAX_PATTERN_REGS * 2 {
            return None;
        }
        let mut uf = uf_init(Count::from(total_raw));
        let mut conjuncts = Vec::new();
        inputs.selection.condition.flatten_conjuncts(&mut conjuncts);
        let mut join_unifications = 0_usize;
        let mut residual_conjuncts: Vec<&Scalar> = Vec::with_capacity(conjuncts.len());
        for conjunct in conjuncts {
            if let Scalar::Compare(Comparator::Equal, l_expr, r_expr) = conjunct
                && let Some(pair) = extract_cross_id_eq(
                    l_expr,
                    r_expr,
                    &left.output_cols,
                    &right.output_cols,
                    left_reg_count,
                )
            {
                uf_union(&mut uf, pair.left, pair.right);
                join_unifications += 1;
                continue;
            }
            residual_conjuncts.push(conjunct);
        }
        if join_unifications == 0 {
            return None;
        }
        let mut raw_links = Vec::with_capacity(left.links.len() + right.links.len());
        raw_links.extend(left.links.iter().cloned());
        for link in &right.links {
            raw_links.push(offset_link(link, left_reg_count)?);
        }
        let unified = build_unified_regs(left, right, &raw_links, &mut uf)?;
        let parts = remap_structural_parts(left, right, raw_links, unified.raw_to_dense)?;
        let left_count_len = Count::from(left.child_counts.len());
        let slots = unified.raw_to_dense;
        let zero = Count::from(0_usize);
        let mut left_mapped = Vec::with_capacity(left.output_cols.len());
        for &col in &left.output_cols {
            left_mapped.push(remap_out_col(col, slots, zero, zero)?);
        }
        let mut right_mapped = Vec::with_capacity(right.output_cols.len());
        for &col in &right.output_cols {
            right_mapped.push(remap_out_col(col, slots, left_reg_count, left_count_len)?);
        }
        let pair_map = PrefixColMap::Pair {
            left: &left_mapped,
            right: &right_mapped,
        };
        let mut merged = ChainState {
            elements_rel: inputs.elements_rel,
            edges_rel: inputs.edges_rel,
            regs: unified.regs,
            links: parts.links,
            guards: parts.guards,
            checks: parts.checks,
            child_counts: parts.child_counts,
            upstream_text_kinds: Vec::new(),
            upstream_text_fields: Vec::new(),
            rhs_text_kinds: Vec::new(),
            rhs_text_fields: Vec::new(),
            upstream_all_spans: Presence::Absent,
            rhs_all_spans: Presence::Absent,
            output_cols: Box::new([]),
            dedup: PrefixDedup::None,
            mode: PrefixMaterializeMode::Direct,
        };
        collect_inner_upstream_buckets(inputs, &mut merged);
        for conjunct in residual_conjuncts {
            self.patterns
                .apply_one_conjunct(&mut merged, Conjunct(conjunct), pair_map, symbols, compiler)
                .compiled()?;
        }
        for reg in &mut merged.regs {
            self.semijoins.refresh_unfiltered_text(reg);
        }
        if prefix_patterns::is_connected(&merged) == Presence::Absent {
            return None;
        }
        merged.output_cols = project_pair_outputs(inputs.selection, pair_map)?;
        let prev_dedup =
            if left.dedup == PrefixDedup::Distinct || right.dedup == PrefixDedup::Distinct {
                PrefixDedup::Distinct
            } else {
                PrefixDedup::None
            };
        prefix_patterns::finalize_multiplicity(
            &mut merged,
            inputs.selection.multiplicity,
            prev_dedup,
        );
        Some(merged)
    }

    /// Compile one 2-source `Select` step joining two [`ChainState`]s (inner join or `ProbeMark::Probed`).
    fn compile_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        [left_res, right_res]: [ResolvedInputChain; 2],
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState> {
        let left = left_res.chain;
        let right = right_res.chain;
        if left.mode != PrefixMaterializeMode::Direct || right.mode != PrefixMaterializeMode::Direct
        {
            return None;
        }
        let elements_rel = prefix_patterns::merged_rel_option(prefix_patterns::merge_opt_rel(
            left.elements_rel,
            right.elements_rel,
        )?);
        let edges_rel = prefix_patterns::merged_rel_option(prefix_patterns::merge_opt_rel(
            left.edges_rel,
            right.edges_rel,
        )?);

        let probed_side = match ctx.args.probe {
            ProbeMark::Probed(ord) if usize::from(ord) < 2 => Some(ord),
            ProbeMark::Unmarked | ProbeMark::Filtered(_) => None,
            ProbeMark::Probed(_) => return None,
        };
        if let Some(probed) = probed_side {
            let kept_dedup = if usize::from(probed) == 0 {
                right.dedup
            } else {
                left.dedup
            };
            if kept_dedup == PrefixDedup::Distinct
                && ctx.selection.multiplicity == Multiplicity::All
            {
                return None;
            }
            return self
                .semijoins
                .compile_probed_semijoin(
                    &ProbedJoinSpec {
                        left: &left,
                        right: &right,
                        probed_side: probed,
                        selection: ctx.selection,
                        elements_rel,
                        edges_rel,
                        probed_direct: if usize::from(probed) == 0 {
                            left_res.is_direct
                        } else {
                            right_res.is_direct
                        },
                    },
                    symbols,
                    compiler,
                )
                .compiled();
        }
        if (left.dedup == PrefixDedup::Distinct || right.dedup == PrefixDedup::Distinct)
            && ctx.selection.multiplicity == Multiplicity::All
        {
            return None;
        }
        self.compile_inner_join_pair(
            &InnerJoinInputs {
                left: &left,
                right: &right,
                left_direct: left_res.is_direct,
                right_direct: right_res.is_direct,
                elements_rel,
                edges_rel,
                selection: ctx.selection,
            },
            symbols,
            compiler,
        )
    }
}

impl<I: Instruments, P: PrefixPatternsServicePort, S: PrefixSemijoinsServicePort>
    PrefixJoinsServicePort for PrefixJoinsService<I, P, S>
{
    fn compile_select_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::compile_select_pair)).into();
        let start = kit.enter(point);
        let result = if ctx.selection.admission.is_some() {
            None
        } else {
            self.patterns
                .resolve_pair_inputs(ctx.graph, ctx.bound, Chains(ctx.chains))
                .compiled()
                .and_then(|sources| self.compile_pair(ctx, sources, symbols, compiler))
        };
        let outcome = if result.is_some() {
            stringify!(Bound)
        } else {
            stringify!(Declined)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
}
