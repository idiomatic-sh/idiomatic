//! Closed boolean algebra over [`FieldCondition`] and per-register [`NodeCheck`] lowering.
use super::interface::PrefixFieldsServicePort;
use crate::compare::types::{Comparator, LiteralWord, Membership, Scalar};
use crate::prepare::concepts::prefix::schema::Unsatisfiable;
use crate::prepare::concepts::prefix::schema::{
    ChainState, KindConstraint, PrefixColMap, RegState,
};
use crate::prepare::concepts::prefix::types::ConditionNeeds;
use crate::prepare::concepts::prefix::types::FieldConstraint;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    FieldCondition, NodeCheck, PrefixCondition, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use instrumentation::Instruments;
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Resolve a `Scalar::Column(src, col, Symbol)` referencing a `Field` column in `cols`.
fn resolve_field_col(scalar: &Scalar, cols: PrefixColMap<'_>) -> Option<PrefixReg> {
    let Scalar::Column(_, _, CellKind::Symbol) = scalar else {
        return None;
    };
    match PrefixOutCol::try_from((scalar, cols)).ok()? {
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
                cond: lhs.cond & rhs.cond,
            })
        }
        Scalar::Or(left, right) => {
            let lhs = compile_field_inner(left, cols, empty_word)?;
            let rhs = compile_field_inner(right, cols, empty_word)?;
            (lhs.reg == rhs.reg).then(|| RegFieldCond {
                reg: lhs.reg,
                cond: lhs.cond | rhs.cond,
            })
        }
        Scalar::Not(inner) => {
            let res = compile_field_inner(inner, cols, empty_word)?;
            Some(RegFieldCond {
                reg: res.reg,
                cond: !res.cond,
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
                nodes.push(NodeCheck::try_from(register).ok()?);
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

/// Lower one compile-time [`RegState`] into a self-contained runtime [`NodeCheck`].
impl TryFrom<&RegState> for NodeCheck {
    type Error = Unsatisfiable;
    fn try_from(reg: &RegState) -> Result<Self, Self::Error> {
        if FieldConstraint::from(&reg.field) == FieldConstraint::Never {
            return Err(Unsatisfiable);
        }
        let required_kinds: Box<[LiteralWord]> =
            match KindConstraint::from((&reg.expr, reg.reads_base_text)) {
                KindConstraint::Only(words) => {
                    if words.is_empty() {
                        return Err(Unsatisfiable);
                    }
                    words.into_boxed_slice()
                }
                KindConstraint::Any => Box::new([]),
            };
        let condition = PrefixCondition::try_from((reg.expr.clone(), required_kinds.as_ref()))?;
        let needs = ConditionNeeds::from(&condition);
        Ok(Self {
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
            KindConstraint::from((&reg.expr, Presence::Present))
            && !words.is_empty()
        {
            sink.kinds.extend(words);
        } else {
            *sink.all_spans = Presence::Present;
        }
    }
}
