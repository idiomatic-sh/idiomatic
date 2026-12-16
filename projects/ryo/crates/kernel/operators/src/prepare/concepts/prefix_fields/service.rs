//! Closed boolean algebra over [`FieldCondition`] and per-register [`NodeCheck`] lowering.
use super::interface::PrefixFieldsServicePort;
use crate::compare::types::{Comparator, LiteralWord, Membership, Scalar};
use crate::prepare::concepts::prefix::schema::FieldBinding;
use crate::prepare::concepts::prefix::schema::PrefixColumnProjection;
use crate::prepare::concepts::prefix::schema::ResidualFilter;
use crate::prepare::concepts::prefix::schema::{KindConstraint, PrefixColMap, RegState};
use crate::prepare::concepts::prefix::types::ConditionNeeds;
use crate::prepare::concepts::prefix::types::FieldConstraint;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    FieldCondition, NodeCheck, PrefixCondition, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix::types::{PrefixAtom, PrefixExpr};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Resolve a `Scalar::Column(src, col, Symbol)` referencing a `Field` column in `cols`.
fn resolve_field_col(scalar: &Scalar, cols: PrefixColMap<'_>) -> Option<PrefixReg> {
    let Scalar::Column(_, _, CellKind::Symbol) = scalar else {
        return None;
    };
    match Option::<PrefixOutCol>::from(PrefixColumnProjection(scalar, cols))? {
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

/// Compiled register + field predicate pair for one register.
struct RegFieldCond {
    /// Target register whose `field_of(pos)` is tested.
    pub reg: PrefixReg,
    /// Canonical field predicate.
    pub cond: FieldCondition,
}

/// Compile a field predicate, declining mixed-register comparisons.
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
    fn bind_field(
        &self,
        registers: &mut [RegState],
        scalar: &Scalar,
        cols: PrefixColMap<'_>,
        empty: TextLookup,
    ) -> FieldBinding {
        let empty_word = match empty {
            TextLookup::Found(id) => Some(LiteralWord(u64::from(u32::from(id)))),
            TextLookup::Missing => None,
        };
        let Some(rf) = compile_field_inner(scalar, cols, empty_word) else {
            return FieldBinding::NotField;
        };
        let Some(slot) = registers.get_mut(usize::from(rf.reg.0)) else {
            return FieldBinding::Impossible;
        };
        slot.field = slot.field.clone() & rf.cond;
        if FieldConstraint::from(&slot.field) == FieldConstraint::Never {
            FieldBinding::Impossible
        } else {
            FieldBinding::Applied
        }
    }
    fn bind_nodes(&self, registers: &[RegState]) -> Lowering<Vec<NodeCheck>> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::bind_nodes)).into();
        let start = kit.enter(point);
        let result = (|| {
            let mut nodes = Vec::with_capacity(registers.len());
            for register in registers {
                nodes.push(Option::<NodeCheck>::from(register)?);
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
impl From<&RegState> for Option<NodeCheck> {
    fn from(reg: &RegState) -> Self {
        if FieldConstraint::from(&reg.field) == FieldConstraint::Never {
            return None;
        }
        let required_kinds: Box<[LiteralWord]> =
            match KindConstraint::from((&reg.expr, reg.reads_base_text)) {
                KindConstraint::Only(words) => {
                    if words.is_empty() {
                        return None;
                    }
                    words.into_boxed_slice()
                }
                KindConstraint::Any => Box::new([]),
            };
        let condition = Option::<PrefixCondition>::from(ResidualFilter(
            reg.expr.clone(),
            required_kinds.as_ref(),
        ))?;
        let needs = ConditionNeeds::from(&condition);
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
}

/// Inspect whether a [`PrefixCondition`] needs element `text` bytes and/or raw `span` bytes.
impl From<&PrefixCondition> for ConditionNeeds {
    fn from(cond: &PrefixCondition) -> Self {
        fn visit_atom(atom: &PrefixAtom, needs: &mut ConditionNeeds) {
            match atom {
                PrefixAtom::Text(_) | PrefixAtom::NotText(_) => needs.text = Presence::Present,
                PrefixAtom::SpanRegex(_) => needs.span = Presence::Present,
                PrefixAtom::KindEq(_)
                | PrefixAtom::KindNe(_)
                | PrefixAtom::KindIn(_)
                | PrefixAtom::KindNotIn(_) => {}
            }
        }
        fn visit_expr(expr: &PrefixExpr, needs: &mut ConditionNeeds) {
            match expr {
                PrefixExpr::Atom(atom) => visit_atom(atom, needs),
                PrefixExpr::Not(inner) => visit_expr(inner, needs),
                PrefixExpr::And(items) | PrefixExpr::Or(items) => {
                    for item in items {
                        visit_expr(item, needs);
                    }
                }
            }
        }
        let mut needs = ConditionNeeds {
            text: Presence::Absent,
            span: Presence::Absent,
        };
        match cond {
            PrefixCondition::Always => {}
            PrefixCondition::All(atoms) => {
                for atom in atoms {
                    visit_atom(atom, &mut needs);
                }
            }
            PrefixCondition::Tree(expr) => visit_expr(expr, &mut needs),
        }
        needs
    }
}
