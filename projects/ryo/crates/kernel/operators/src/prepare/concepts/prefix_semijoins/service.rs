//! Compilation of `ProbeMark::Probed` 2-source semijoins into unified host registers or probes.
use super::interface::PrefixSemijoinsServicePort;
use super::schema::ProbedJoinSpec;
use crate::compare::types::{Comparator, Scalar};
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::concepts::predicate_terms::interface::PredicateTermsServicePort as _;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::{
    ChainState, KindConstraint, PrefixColMap, PrefixCompiler, RegState,
};
use crate::prepare::concepts::prefix::types::AntijoinRegPair;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_fields::service::TextBucketSink;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_patterns::schema::Conjunct;
use crate::prepare::concepts::prefix_patterns::service as prefix_patterns;
use crate::prepare::concepts::prefix_predicates::service as prefix_predicates;
use crate::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use crate::prepare::concepts::prefix_probes::schema::SiblingPredicates;
use crate::prepare::concepts::prefix_probes::schema::SiblingSide;
use crate::prepare::types::{BoundGraph, BoundNode};
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Presence;

/// Partitioned conjuncts of a `ProbeMark::Probed` semijoin.
struct ProbedConjuncts<'a> {
    /// Register on `kept` joined to `probed_anchor`.
    host_reg: PrefixReg,
    /// Register on `probed` joined to `host_reg`.
    probed_anchor: PrefixReg,
    /// Conjuncts referencing only `kept`.
    kept: Vec<&'a Scalar>,
    /// Conjuncts referencing only `probed`.
    probed: Vec<&'a Scalar>,
    /// Cross-source conjuncts (for sibling semijoins).
    cross: Vec<&'a Scalar>,
}

/// Whether every `Scalar::Column` inside `scalar` references `expected_source`.
fn scalar_uses_only_source(scalar: &Scalar, expected_source: SourceOrdinal) -> Presence {
    let ok = match scalar {
        Scalar::Column(src, ..) => *src == expected_source,
        Scalar::Value(..) => true,
        Scalar::And(lhs, rhs) | Scalar::Or(lhs, rhs) | Scalar::Compare(_, lhs, rhs) => {
            scalar_uses_only_source(lhs, expected_source) == Presence::Present
                && scalar_uses_only_source(rhs, expected_source) == Presence::Present
        }
        Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
            scalar_uses_only_source(inner, expected_source) == Presence::Present
        }
        Scalar::Member(left, items, _) => {
            scalar_uses_only_source(left, expected_source) == Presence::Present
                && items
                    .iter()
                    .all(|item| scalar_uses_only_source(item, expected_source) == Presence::Present)
        }
        Scalar::RejectedPattern(..) | Scalar::Call(..) => false,
    };
    if ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Partition `selection.condition` into the primary `Id == Id` join pair and kept/probed/cross conjuncts.
fn split_probed_conjuncts<'a>(
    condition: &'a Scalar,
    kept_ord: SourceOrdinal,
    probed_ord: SourceOrdinal,
    kept_map: PrefixColMap<'_>,
    probed_map: PrefixColMap<'_>,
) -> Option<ProbedConjuncts<'a>> {
    let mut conjuncts = Vec::new();
    condition.flatten_conjuncts(&mut conjuncts);
    let mut host_pair: Option<(PrefixReg, PrefixReg)> = None;
    let mut kept_conjuncts: Vec<&'a Scalar> = Vec::new();
    let mut probed_conjuncts: Vec<&'a Scalar> = Vec::new();
    let mut cross_conjuncts: Vec<&'a Scalar> = Vec::new();

    for conjunct in conjuncts {
        if let Scalar::Compare(Comparator::Equal, l_expr, r_expr) = conjunct {
            let l_kept = prefix_patterns::resolve_out_col(l_expr, kept_map);
            let r_probed = prefix_patterns::resolve_out_col(r_expr, probed_map);
            let r_kept = prefix_patterns::resolve_out_col(r_expr, kept_map);
            let l_probed = prefix_patterns::resolve_out_col(l_expr, probed_map);
            match (l_kept, r_probed, r_kept, l_probed) {
                (
                    Some(PrefixOutCol::Tree(_, PrefixPhysicalCol::File)),
                    Some(PrefixOutCol::Tree(_, PrefixPhysicalCol::File)),
                    _,
                    _,
                )
                | (
                    _,
                    _,
                    Some(PrefixOutCol::Tree(_, PrefixPhysicalCol::File)),
                    Some(PrefixOutCol::Tree(_, PrefixPhysicalCol::File)),
                ) => continue,
                (
                    Some(PrefixOutCol::Tree(kr, PrefixPhysicalCol::Id)),
                    Some(PrefixOutCol::Tree(pr, PrefixPhysicalCol::Id)),
                    _,
                    _,
                )
                | (
                    _,
                    _,
                    Some(PrefixOutCol::Tree(kr, PrefixPhysicalCol::Id)),
                    Some(PrefixOutCol::Tree(pr, PrefixPhysicalCol::Id)),
                ) => {
                    if host_pair.is_some() {
                        return None;
                    }
                    host_pair = Some((kr, pr));
                    continue;
                }
                _ => {}
            }
        }
        if scalar_uses_only_source(conjunct, kept_ord) == Presence::Present {
            kept_conjuncts.push(conjunct);
        } else if scalar_uses_only_source(conjunct, probed_ord) == Presence::Present {
            probed_conjuncts.push(conjunct);
        } else {
            cross_conjuncts.push(conjunct);
        }
    }
    let (host_reg, probed_anchor) = host_pair?;
    Some(ProbedConjuncts {
        host_reg,
        probed_anchor,
        kept: kept_conjuncts,
        probed: probed_conjuncts,
        cross: cross_conjuncts,
    })
}

/// Project output columns belonging solely to the kept side of a probed semijoin.
fn project_kept_outputs(
    selection: &Selection,
    kept_ord: SourceOrdinal,
    kept_cols: &[PrefixOutCol],
) -> Option<Box<[PrefixOutCol]>> {
    let mut output_cols = Vec::with_capacity(selection.values.len());
    for value in &selection.values {
        match value {
            Scalar::Column(src, col, _) if *src == kept_ord => {
                let Ok(idx) = usize::try_from(u32::from(*col)) else {
                    return None;
                };
                output_cols.push(*kept_cols.get(idx)?);
            }
            Scalar::Value(kind, word) => output_cols.push(PrefixOutCol::Const(*kind, *word)),
            Scalar::Column(..)
            | Scalar::Compare(..)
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

/// Record text-validation buckets from a non-unified probed chain onto `next.upstream_*`.
/// Because `choose_pair_partner` can swap evaluation order when `kept` is `Heavy` (e.g. `Axis`)
/// and `probed` is light/selective — and `step_select_pair` pulls both sides before testing
/// kept filters — probed buckets must always be validated upstream.
fn record_probed_upstream_buckets(
    next: &mut ChainState,
    probed_copy: &ChainState,
    probed_direct: Presence,
) {
    if probed_direct == Presence::Absent {
        prefix_fields::collect_chain_text_buckets(
            probed_copy,
            &mut TextBucketSink {
                kinds: &mut next.upstream_text_kinds,
                fields: &mut next.upstream_text_fields,
                all_spans: &mut next.upstream_all_spans,
            },
        );
    }
}

/// Attach positive or negative probes to retained syntax chains.
#[derive(Clone)]
pub(super) struct PrefixSemijoinsService<I, P, B> {
    /// Recorder selected for this preparation.
    instruments: I,
    /// Resolve input chains and apply scalar conjuncts.
    patterns: P,
    /// Compile existential checks and axis constraints.
    probes: B,
}

impl<I: Instruments, P: PrefixPatternsServicePort, B: PrefixProbesServicePort>
    PrefixSemijoinsService<I, P, B>
{
    /// Bind the worker dependencies for one compilation.
    pub(super) const fn new(instruments: I, patterns: P, probes: B) -> Self {
        Self {
            instruments,
            patterns,
            probes,
        }
    }
    /// Unify a 1-register `Elements` probed chain directly onto `next.regs[host_reg]`.
    fn unify_register(
        &self,
        next: &mut ChainState,
        probed_copy: &ChainState,
        host_reg: PrefixReg,
        probed_direct: Presence,
    ) -> Option<()> {
        let probed_reg = probed_copy.regs.first()?;
        let dst = next.regs.get_mut(usize::from(host_reg.0))?;
        let was_unfiltered_text = dst.unfiltered_text_source;
        let pre_merge_kinds = if dst.reads_base_text == Presence::Present {
            prefix_predicates::extract_kinds(&dst.expr, Presence::Present)
        } else {
            KindConstraint::Any
        };
        let probed_unfiltered_text = probed_reg.unfiltered_text_source;
        dst.expr = prefix_predicates::and_expr(
            dst.expr.clone(),
            probed_reg.expr.clone(),
            Presence::Absent,
        );
        dst.field = prefix_fields::and_field(dst.field.clone(), probed_reg.field.clone());
        if prefix_fields::field_is_false(&dst.field) == Presence::Present {
            return None;
        }
        if probed_reg.must_have_parent == Presence::Present {
            dst.must_have_parent = Presence::Present;
        }
        if probed_reg.reads_base_text == Presence::Present {
            dst.reads_base_text = Presence::Present;
        }
        self.refresh_unfiltered_text(dst);
        if was_unfiltered_text == Presence::Present || probed_unfiltered_text == Presence::Present {
            next.upstream_all_spans = Presence::Present;
        } else if let KindConstraint::Only(words) = pre_merge_kinds
            && !words.is_empty()
        {
            next.upstream_text_kinds.extend(words);
        } else {
            // Host register did not carry a finite pre-merge text bucket.
        }
        if probed_direct == Presence::Absent {
            prefix_fields::collect_chain_text_buckets(
                probed_copy,
                &mut TextBucketSink {
                    kinds: &mut next.upstream_text_kinds,
                    fields: &mut next.upstream_text_fields,
                    all_spans: &mut next.upstream_all_spans,
                },
            );
        }
        Some(())
    }
}

impl<I: Instruments, P: PrefixPatternsServicePort, B: PrefixProbesServicePort>
    PrefixSemijoinsServicePort for PrefixSemijoinsService<I, P, B>
{
    fn refresh_unfiltered_text(&self, reg: &mut RegState) {
        if reg.reads_base_text == Presence::Absent {
            reg.unfiltered_text_source = Presence::Absent;
            return;
        }
        let has_finite_kinds = matches!(
            prefix_predicates::extract_kinds(&reg.expr, Presence::Present),
            KindConstraint::Only(ks) if !ks.is_empty()
        );
        reg.unfiltered_text_source = if has_finite_kinds {
            Presence::Absent
        } else {
            Presence::Present
        };
    }
    fn compile_antijoin_union(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        Chains(chains): Chains<'_>,
        right_branches: &[ChainState],
    ) -> Lowering<ChainState> {
        let result = (|| {
            if args.left_on.len() != args.right_on.len()
                || args.left_on.is_empty()
                || right_branches.is_empty()
            {
                return None;
            }
            let left_res = prefix_patterns::resolve_input_chain(
                graph,
                bound,
                SourceOrdinal::from(0_usize),
                chains,
            )?;
            let mut left = left_res.chain;
            if left.mode != PrefixMaterializeMode::Direct {
                return None;
            }
            let left_shape = bound.source_shapes.first()?;
            let right_shape = bound.source_shapes.get(1)?;
            for branch in right_branches {
                if branch.mode != PrefixMaterializeMode::Direct {
                    return None;
                }
                left.elements_rel = prefix_patterns::merged_rel_option(
                    prefix_patterns::merge_opt_rel(left.elements_rel, branch.elements_rel)?,
                );
                left.edges_rel = prefix_patterns::merged_rel_option(
                    prefix_patterns::merge_opt_rel(left.edges_rel, branch.edges_rel)?,
                );
                let pair: AntijoinRegPair = Option::from(self.probes.resolve_antijoin_pair(
                    &left,
                    branch,
                    left_shape,
                    right_shape,
                    args,
                ))?;
                let check = Option::from(self.probes.chain_to_existential_check(
                    branch,
                    pair.rhs,
                    pair.host,
                    CheckPolarity::NotExists,
                ))?;
                prefix_fields::collect_chain_text_buckets(
                    branch,
                    &mut TextBucketSink {
                        kinds: &mut left.rhs_text_kinds,
                        fields: &mut left.rhs_text_fields,
                        all_spans: &mut left.rhs_all_spans,
                    },
                );
                left.checks.push(check);
            }
            Some(left)
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }

    fn unify_single_reg_probed(
        &self,
        next: &mut ChainState,
        probed_copy: &ChainState,
        host_reg: PrefixReg,
        probed_direct: Presence,
    ) -> Lowering<()> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::unify_single_reg_probed)).into();
        let start = kit.enter(point);
        let result = self.unify_register(next, probed_copy, host_reg, probed_direct);
        let outcome = if result.is_some() {
            stringify!(Unified)
        } else {
            stringify!(Declined)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }

    /// Compile a `ProbeMark::Probed(probed_side)` semijoin.
    /// Unifies 1-register `Elements` semijoins directly onto `kept.regs[host_reg]` so their
    /// `required_kinds` and selective predicates become first-class rarest-kind anchors.
    fn compile_probed_semijoin(
        &self,
        spec: &ProbedJoinSpec<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        let result = (|| {
            let kept_idx = 1 - usize::from(spec.probed_side);
            let kept_ord = SourceOrdinal::from(kept_idx);
            let (kept, probed) = if kept_idx == 0 {
                (spec.left, spec.right)
            } else {
                (spec.right, spec.left)
            };
            let output_cols = project_kept_outputs(spec.selection, kept_ord, &kept.output_cols)?;
            let kept_map = PrefixColMap::Side {
                source: kept_ord,
                cols: &kept.output_cols,
            };
            let probed_map = PrefixColMap::Side {
                source: spec.probed_side,
                cols: &probed.output_cols,
            };
            let split = split_probed_conjuncts(
                &spec.selection.condition,
                kept_ord,
                spec.probed_side,
                kept_map,
                probed_map,
            )?;
            let mut next = kept.clone();
            prefix_fields::promote_rhs_to_upstream(&mut next);
            next.elements_rel = spec.elements_rel;
            next.edges_rel = spec.edges_rel;
            for conjunct in split.kept {
                let () = Option::from(self.patterns.apply_one_conjunct(
                    &mut next,
                    Conjunct(conjunct),
                    kept_map,
                    symbols,
                    compiler,
                ))?;
            }
            let mut probed_copy = probed.clone();
            for conjunct in split.probed {
                let () = Option::from(self.patterns.apply_one_conjunct(
                    &mut probed_copy,
                    Conjunct(conjunct),
                    probed_map,
                    symbols,
                    compiler,
                ))?;
            }

            if !split.cross.is_empty() {
                let check = Option::from(self.probes.bind_sibling(
                    SiblingSide {
                        chain: &next,
                        parent: split.host_reg,
                        columns: kept_map,
                    },
                    SiblingSide {
                        chain: &probed_copy,
                        parent: split.probed_anchor,
                        columns: probed_map,
                    },
                    SiblingPredicates(&split.cross),
                ))?;
                record_probed_upstream_buckets(&mut next, &probed_copy, spec.probed_direct);
                next.checks.push(check);
            } else if probed_copy.regs.len() == 1
                && probed_copy.links.is_empty()
                && probed_copy.guards.is_empty()
                && probed_copy.checks.is_empty()
                && probed_copy.child_counts.is_empty()
            {
                let () = Option::from(self.unify_single_reg_probed(
                    &mut next,
                    &probed_copy,
                    split.host_reg,
                    spec.probed_direct,
                ))?;
            } else {
                let check = Option::from(self.probes.chain_to_existential_check(
                    &probed_copy,
                    split.probed_anchor,
                    split.host_reg,
                    CheckPolarity::Exists,
                ))?;
                record_probed_upstream_buckets(&mut next, &probed_copy, spec.probed_direct);
                next.checks.push(check);
            }
            next.output_cols = output_cols;
            prefix_patterns::finalize_multiplicity(
                &mut next,
                spec.selection.multiplicity,
                kept.dedup,
            );
            Some(next)
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
}
