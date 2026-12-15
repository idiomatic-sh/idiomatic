//! Closed boolean algebra over [`FieldCondition`] and per-register [`NodeCheck`] lowering.
use super::interface::PrefixFieldsServicePort;
use crate::compare::types::{Comparator, LiteralWord, Membership, Scalar};
use crate::prepare::concepts::prefix::schema::{
    ChainState, CompiledExpr, KindConstraint, PrefixColMap, RegState,
};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, FieldCondition, NodeCheck, PrefixAtom, PrefixCondition, PrefixDedup,
    PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_predicates::service as prefix_predicates;
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Unconstrained field predicate accepting every field including `NO_FIELD`.
#[must_use = "Pass the unconstrained field predicate into a new register or node check."]
pub(crate) fn field_always() -> FieldCondition {
    FieldCondition::Negative {
        words: Box::new([]),
        matches_empty: Presence::Present,
    }
}

/// Whether `cond` trivially accepts every field including `NO_FIELD`.
#[must_use = "Check whether a field condition is unconstrained before omitting field checks."]
pub(crate) fn field_is_always(cond: &FieldCondition) -> Presence {
    match cond {
        FieldCondition::Negative {
            words,
            matches_empty: Presence::Present,
        } if words.is_empty() => Presence::Present,
        FieldCondition::Positive { .. } | FieldCondition::Negative { .. } => Presence::Absent,
    }
}

/// Whether `cond` is statically unsatisfiable.
#[must_use = "Check whether a field condition is unsatisfiable before accepting a pattern."]
pub(crate) fn field_is_false(cond: &FieldCondition) -> Presence {
    match cond {
        FieldCondition::Positive {
            words,
            matches_empty: Presence::Absent,
        } if words.is_empty() => Presence::Present,
        FieldCondition::Positive { .. } | FieldCondition::Negative { .. } => Presence::Absent,
    }
}

/// Negate a [`FieldCondition`] exactly, preserving `NO_FIELD` (`matches_empty`) semantics.
#[must_use = "Use the negated field condition in the compiled predicate."]
pub(crate) fn negate_field(cond: FieldCondition) -> FieldCondition {
    let flip = |pres: Presence| match pres {
        Presence::Present => Presence::Absent,
        Presence::Absent => Presence::Present,
    };
    match cond {
        FieldCondition::Positive {
            words,
            matches_empty,
        } => FieldCondition::Negative {
            words,
            matches_empty: flip(matches_empty),
        },
        FieldCondition::Negative {
            words,
            matches_empty,
        } => FieldCondition::Positive {
            words,
            matches_empty: flip(matches_empty),
        },
    }
}

/// Logical AND of two [`FieldCondition`] values.
#[must_use = "Use the intersected field condition in the compiled predicate."]
pub(crate) fn and_field(left: FieldCondition, right: FieldCondition) -> FieldCondition {
    let both = |lhs: Presence, rhs: Presence| {
        if lhs == Presence::Present && rhs == Presence::Present {
            Presence::Present
        } else {
            Presence::Absent
        }
    };
    match (left, right) {
        (
            FieldCondition::Positive {
                words: lhs,
                matches_empty: l_emp,
            },
            FieldCondition::Positive {
                words: rhs,
                matches_empty: r_emp,
            },
        ) => {
            let inter: Vec<LiteralWord> = lhs
                .iter()
                .copied()
                .filter(|word| rhs.binary_search(word).is_ok())
                .collect();
            FieldCondition::Positive {
                words: inter.into_boxed_slice(),
                matches_empty: both(l_emp, r_emp),
            }
        }
        (
            FieldCondition::Positive {
                words: pos,
                matches_empty: p_emp,
            },
            FieldCondition::Negative {
                words: neg,
                matches_empty: n_emp,
            },
        )
        | (
            FieldCondition::Negative {
                words: neg,
                matches_empty: n_emp,
            },
            FieldCondition::Positive {
                words: pos,
                matches_empty: p_emp,
            },
        ) => {
            let diff: Vec<LiteralWord> = pos
                .iter()
                .copied()
                .filter(|word| neg.binary_search(word).is_err())
                .collect();
            FieldCondition::Positive {
                words: diff.into_boxed_slice(),
                matches_empty: both(p_emp, n_emp),
            }
        }
        (
            FieldCondition::Negative {
                words: lhs,
                matches_empty: l_emp,
            },
            FieldCondition::Negative {
                words: rhs,
                matches_empty: r_emp,
            },
        ) => {
            let mut merged = Vec::with_capacity(lhs.len() + rhs.len());
            merged.extend_from_slice(&lhs);
            merged.extend_from_slice(&rhs);
            merged.sort_unstable();
            merged.dedup();
            FieldCondition::Negative {
                words: merged.into_boxed_slice(),
                matches_empty: both(l_emp, r_emp),
            }
        }
    }
}

/// Logical OR of two [`FieldCondition`] values via De Morgan's law.
#[must_use = "Use the unioned field condition in the compiled predicate."]
pub(crate) fn or_field(left: FieldCondition, right: FieldCondition) -> FieldCondition {
    negate_field(and_field(negate_field(left), negate_field(right)))
}

/// Resolve a `Scalar::Column(src, col, Symbol)` referencing a `Field` column in `cols`.
fn resolve_field_col(scalar: &Scalar, cols: PrefixColMap<'_>) -> Option<PrefixReg> {
    let Scalar::Column(source, col, CellKind::Symbol) = scalar else {
        return None;
    };
    match prefix_predicates::resolve_col_map(cols, *source, *col)? {
        PrefixOutCol::Tree(reg, PrefixPhysicalCol::Field) => Some(reg),
        PrefixOutCol::Tree(
            _,
            PrefixPhysicalCol::Id
            | PrefixPhysicalCol::Kind
            | PrefixPhysicalCol::Text
            | PrefixPhysicalCol::File
            | PrefixPhysicalCol::Span
            | PrefixPhysicalCol::Ordinal,
        )
        | PrefixOutCol::Const(..)
        | PrefixOutCol::ConstText(_)
        | PrefixOutCol::ChildCount(..) => None,
    }
}

/// Build a canonical [`FieldCondition`] from a slice of symbol words and membership polarity.
fn build_field_membership(
    words: &[LiteralWord],
    membership: Membership,
    empty_word: Option<LiteralWord>,
) -> Option<FieldCondition> {
    let mut sorted = Vec::with_capacity(words.len());
    for &word in words {
        if word.0 == u64::MAX {
            return None;
        }
        sorted.push(word);
    }
    sorted.sort_unstable();
    sorted.dedup();
    let has_empty = empty_word.is_some_and(|emp| sorted.binary_search(&emp).is_ok());
    Some(match membership {
        Membership::Inside => FieldCondition::Positive {
            words: sorted.into_boxed_slice(),
            matches_empty: if has_empty {
                Presence::Present
            } else {
                Presence::Absent
            },
        },
        Membership::Outside | Membership::OutsidePresent => FieldCondition::Negative {
            words: sorted.into_boxed_slice(),
            matches_empty: if has_empty {
                Presence::Absent
            } else {
                Presence::Present
            },
        },
    })
}

/// Compiled register + field predicate pair returned by [`compile_field_scalar`].
pub(crate) struct RegFieldCond {
    /// Target register whose `field_of(pos)` is tested.
    pub reg: PrefixReg,
    /// Canonical field predicate.
    pub cond: FieldCondition,
}

/// Compile a scalar predicate over one register's `Field` column into [`RegFieldCond`].
pub(crate) fn compile_field_scalar(
    scalar: &Scalar,
    cols: PrefixColMap<'_>,
    empty_word: Option<LiteralWord>,
) -> Option<RegFieldCond> {
    compile_field_inner(scalar, cols, empty_word)
}

/// Recursive helper for [`compile_field_scalar`].
fn compile_field_inner(
    scalar: &Scalar,
    cols: PrefixColMap<'_>,
    empty_word: Option<LiteralWord>,
) -> Option<RegFieldCond> {
    match scalar {
        Scalar::And(left, right) => {
            let lhs = compile_field_inner(left, cols, empty_word)?;
            let rhs = compile_field_inner(right, cols, empty_word)?;
            (lhs.reg == rhs.reg).then(|| RegFieldCond {
                reg: lhs.reg,
                cond: and_field(lhs.cond, rhs.cond),
            })
        }
        Scalar::Or(left, right) => {
            let lhs = compile_field_inner(left, cols, empty_word)?;
            let rhs = compile_field_inner(right, cols, empty_word)?;
            (lhs.reg == rhs.reg).then(|| RegFieldCond {
                reg: lhs.reg,
                cond: or_field(lhs.cond, rhs.cond),
            })
        }
        Scalar::Not(inner) => {
            let res = compile_field_inner(inner, cols, empty_word)?;
            Some(RegFieldCond {
                reg: res.reg,
                cond: negate_field(res.cond),
            })
        }
        Scalar::Compare(op @ (Comparator::Equal | Comparator::NotEqual), left, right) => {
            let (reg, word) = match (left.as_ref(), right.as_ref()) {
                (col_expr, Scalar::Value(CellKind::Symbol, literal))
                | (Scalar::Value(CellKind::Symbol, literal), col_expr) => (
                    resolve_field_col(col_expr, cols)?,
                    LiteralWord(u64::from(*literal)),
                ),
                _ => return None,
            };
            let membership = if *op == Comparator::Equal {
                Membership::Inside
            } else {
                Membership::Outside
            };
            let cond = build_field_membership(&[word], membership, empty_word)?;
            Some(RegFieldCond { reg, cond })
        }
        Scalar::Member(left, items, membership) => {
            let reg = resolve_field_col(left, cols)?;
            let mut words = Vec::with_capacity(items.len());
            for item in items {
                let Scalar::Value(CellKind::Symbol, word) = item else {
                    return None;
                };
                words.push(LiteralWord(u64::from(*word)));
            }
            let cond = build_field_membership(&words, *membership, empty_word)?;
            Some(RegFieldCond { reg, cond })
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, membership) => {
            let reg = resolve_field_col(left, cols)?;
            let cond = build_field_membership(&set.words, *membership, empty_word)?;
            Some(RegFieldCond { reg, cond })
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => None,
    }
}

/// Selected syntax fields for prefix compilation.
#[derive(Clone)]
pub(super) struct PrefixFieldsService<I> {
    /// Record prefix decisions.
    instruments: I,
}
impl<I: Instruments> PrefixFieldsService<I> {
    /// Install the caller's selection.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> PrefixFieldsServicePort for PrefixFieldsService<I> {
    fn bind_nodes(&self, registers: &[RegState]) -> Lowering<Vec<NodeCheck>> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::bind_nodes)).into();
        let start = kit.enter(point);
        let result = (|| {
            let mut nodes = Vec::with_capacity(registers.len());
            for register in registers {
                nodes.push(build_node_check(register)?);
            }
            Some(nodes)
        })();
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

/// Unconstrained [`NodeCheck`] accepting any position.
pub(crate) fn always_node_check() -> NodeCheck {
    NodeCheck {
        required_kinds: Box::new([]),
        condition: PrefixCondition::Always,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
        seed: None,
    }
}

/// Lower one compile-time [`RegState`] into a self-contained runtime [`NodeCheck`].
/// Returns `None` if the register is statically unsatisfiable.
pub(crate) fn build_node_check(reg: &RegState) -> Option<NodeCheck> {
    if field_is_false(&reg.field) == Presence::Present {
        return None;
    }
    let required_kinds: Box<[LiteralWord]> =
        match prefix_predicates::extract_kinds(&reg.expr, reg.reads_base_text) {
            KindConstraint::Only(words) => {
                if words.is_empty() {
                    return None;
                }
                words.into_boxed_slice()
            }
            KindConstraint::Any => Box::new([]),
        };
    let condition = prefix_predicates::simplify_for_kinds(reg.expr.clone(), &required_kinds)?;
    let needs = prefix_predicates::condition_needs(&condition);
    Some(NodeCheck {
        required_kinds,
        condition,
        field: reg.field.clone(),
        must_have_parent: reg.must_have_parent,
        reads_base_text: reg.reads_base_text,
        needs_text: needs.text,
        needs_span: needs.span,
        seed: None,
    })
}

/// Sink accumulating kind/field/full-span validation requirements from an upstream or RHS chain.
pub(crate) struct TextBucketSink<'a> {
    /// Kind words whose `TextCarriage::Carries` spans require validation.
    pub kinds: &'a mut Vec<LiteralWord>,
    /// Positive non-empty field words whose `TextCarriage::Carries` spans require validation.
    pub fields: &'a mut Vec<LiteralWord>,
    /// Raised to `Present` when any text-reading source lacked a finite kind/field bucket.
    pub all_spans: &'a mut Presence,
}

/// Promote all right-hand-side (`Axis` / `Antijoin` / `Probed`) text-validation buckets to upstream
/// so a subsequent filter cannot short-circuit to `Empty` before validating a non-empty RHS pull.
pub(crate) fn promote_rhs_to_upstream(chain: &mut ChainState) {
    if !chain.rhs_text_kinds.is_empty() {
        chain.upstream_text_kinds.append(&mut chain.rhs_text_kinds);
    }
    if !chain.rhs_text_fields.is_empty() {
        chain
            .upstream_text_fields
            .append(&mut chain.rhs_text_fields);
    }
    if chain.rhs_all_spans == Presence::Present {
        chain.upstream_all_spans = Presence::Present;
        chain.rhs_all_spans = Presence::Absent;
    }
}

/// Collect all upstream text-reading kind, field, and full-span validation requirements from `chain`.
pub(crate) fn collect_chain_text_buckets(chain: &ChainState, sink: &mut TextBucketSink<'_>) {
    sink.kinds.extend_from_slice(&chain.upstream_text_kinds);
    sink.kinds.extend_from_slice(&chain.rhs_text_kinds);
    sink.fields.extend_from_slice(&chain.upstream_text_fields);
    sink.fields.extend_from_slice(&chain.rhs_text_fields);
    if chain.upstream_all_spans == Presence::Present || chain.rhs_all_spans == Presence::Present {
        *sink.all_spans = Presence::Present;
    }
    for reg in &chain.regs {
        if reg.reads_base_text != Presence::Present {
            continue;
        }
        if reg.unfiltered_text_source == Presence::Present {
            *sink.all_spans = Presence::Present;
        } else if let KindConstraint::Only(words) =
            prefix_predicates::extract_kinds(&reg.expr, Presence::Present)
            && !words.is_empty()
        {
            sink.kinds.extend(words);
        } else {
            *sink.all_spans = Presence::Present;
        }
    }
}

/// Map a physical column ordinal (`0..=4`) of `TreeForm::Elements` to [`PrefixPhysicalCol`].
fn physical_col(ordinal: ColumnNumber) -> Option<PrefixPhysicalCol> {
    match u32::from(ordinal) {
        0 => Some(PrefixPhysicalCol::Id),
        1 => Some(PrefixPhysicalCol::Kind),
        2 => Some(PrefixPhysicalCol::Text),
        3 => Some(PrefixPhysicalCol::File),
        4 => Some(PrefixPhysicalCol::Span),
        _ => None,
    }
}

/// Build the initial [`ChainState`] for a direct `BoundSource::Tree { form: Elements, .. }`.
pub(crate) fn tree_source_chain(
    relation: RelationInput,
    columns: &[ColumnNumber],
    shape: &Shape,
) -> Option<ChainState> {
    let width = shape.as_ref().len();
    let mut output_cols = Vec::with_capacity(width);
    let mut reads_base_text = Presence::Absent;
    if columns.is_empty() {
        for idx in 0..width {
            let Ok(raw_idx) = u32::try_from(idx) else {
                return None;
            };
            let col = physical_col(ColumnNumber::from(raw_idx))?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(PrefixReg(0), col));
        }
    } else {
        if columns.len() != width {
            return None;
        }
        for &ord in columns {
            let col = physical_col(ord)?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(PrefixReg(0), col));
        }
    }
    Some(ChainState {
        elements_rel: Some(relation),
        edges_rel: None,
        regs: vec![RegState {
            expr: CompiledExpr::True,
            field: field_always(),
            must_have_parent: Presence::Absent,
            reads_base_text,
            unfiltered_text_source: reads_base_text,
        }],
        links: Vec::new(),
        guards: Vec::new(),
        checks: Vec::new(),
        child_counts: Vec::new(),
        upstream_text_kinds: Vec::new(),
        upstream_text_fields: Vec::new(),
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
        output_cols: output_cols.into_boxed_slice(),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Whether `chain` is a pure Wave C3b single-register `Elements` chain with no multi-hop structure.
pub(crate) fn is_pure_single_node(chain: &ChainState) -> Presence {
    let pure = chain.regs.len() == 1
        && chain.elements_rel.is_some()
        && chain.edges_rel.is_none()
        && chain.links.is_empty()
        && chain.guards.is_empty()
        && chain.checks.is_empty()
        && chain.child_counts.is_empty()
        && chain.upstream_text_kinds.is_empty()
        && chain.upstream_text_fields.is_empty()
        && chain.rhs_text_kinds.is_empty()
        && chain.rhs_text_fields.is_empty()
        && chain.upstream_all_spans == Presence::Absent
        && chain.rhs_all_spans == Presence::Absent
        && chain.regs.first().is_some_and(|reg| {
            field_is_always(&reg.field) == Presence::Present
                && reg.must_have_parent == Presence::Absent
        })
        && chain.output_cols.iter().all(|col| {
            !matches!(
                col,
                PrefixOutCol::Tree(_, PrefixPhysicalCol::Ordinal | PrefixPhysicalCol::Field)
                    | PrefixOutCol::ChildCount(..)
            )
        });
    if pure {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Whether `condition` contains a positive selective byte/span predicate worth seeding eagerly
/// as a shared `SingleNode` matcher (skipping negated `!=` / `not in` filters that match ~99%).
pub(crate) fn is_selective_seed_condition(
    condition: &PrefixCondition,
    predicates: &[BytePredicate],
) -> Presence {
    let selective = match condition {
        PrefixCondition::Always | PrefixCondition::Tree(_) => false,
        PrefixCondition::All(atoms) => atoms.iter().any(|atom| match *atom {
            PrefixAtom::SpanRegex(_) => true,
            PrefixAtom::Text(pid) => predicates
                .get(usize::try_from(pid.0).unwrap_or(usize::MAX))
                .is_some_and(|pred| {
                    matches!(
                        pred,
                        BytePredicate::Eq(_)
                            | BytePredicate::InSet(_)
                            | BytePredicate::StartsWith(_)
                            | BytePredicate::EndsWith(_)
                            | BytePredicate::Regex(_)
                            | BytePredicate::Glob(_)
                    )
                }),
            PrefixAtom::NotText(_)
            | PrefixAtom::KindEq(_)
            | PrefixAtom::KindNe(_)
            | PrefixAtom::KindIn(_)
            | PrefixAtom::KindNotIn(_) => false,
        }),
    };
    if selective {
        Presence::Present
    } else {
        Presence::Absent
    }
}
