//! Compile `Select` scalar predicates into deduplicated byte predicates and evaluate them directly.

use crate::compare::types::{
    BoundComparison, BoundPredicate, Comparator, LiteralWord, Membership, PredicateOutcome, Scalar,
};
use crate::prepare::concepts::prefix::schema::{
    CompiledExpr, KindConstraint, PredKey, PrefixColMap, PrefixCompiler,
};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ConditionNeeds, PrefixAtom, PrefixCondition, PrefixExpr, PrefixOutCol,
    PrefixPatternBytes, PrefixPhysicalCol, PrefixPredicateId, PrefixReg,
};
use ryo_symbols::{Lookup, TextBytes, TextId};
use ryo_table::CellKind;
use ryo_tree::Presence;

/// Resolve a non-null symbol `LiteralWord` to its owned dictionary bytes.
fn symbol_bytes(word: LiteralWord, symbols: &impl Lookup) -> Option<PrefixPatternBytes> {
    if word.0 == u64::MAX {
        return None;
    }
    let Ok(id) = u32::try_from(word.0) else {
        return None;
    };
    let bytes: &[u8] = symbols.text(TextId::from(id)).into();
    Some(PrefixPatternBytes(bytes.into()))
}

/// Intern a [`BytePredicate`] into `compiler`, deduplicating identical predicates.
pub(crate) fn intern_predicate(
    compiler: &mut PrefixCompiler,
    key: PredKey,
    pred: BytePredicate,
) -> Option<PrefixPredicateId> {
    if let Some(&id) = compiler.pred_index.get(&key) {
        return Some(id);
    }
    let Ok(raw) = u32::try_from(compiler.predicates.len()) else {
        return None;
    };
    let id = PrefixPredicateId(raw);
    compiler.predicates.push(pred);
    let _old = compiler.pred_index.insert(key, id);
    Some(id)
}

/// Convert a [`CompiledExpr`] (known not to be `True`/`False`) into a [`PrefixExpr`].
pub(crate) fn into_prefix_expr(expr: CompiledExpr) -> Option<PrefixExpr> {
    match expr {
        CompiledExpr::Atom(atom) => Some(PrefixExpr::Atom(atom)),
        CompiledExpr::Not(inner) => Some(PrefixExpr::Not(Box::new(into_prefix_expr(*inner)?))),
        CompiledExpr::And(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(into_prefix_expr(item)?);
            }
            Some(PrefixExpr::And(out.into_boxed_slice()))
        }
        CompiledExpr::Or(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(into_prefix_expr(item)?);
            }
            Some(PrefixExpr::Or(out.into_boxed_slice()))
        }
        CompiledExpr::True | CompiledExpr::False => None,
    }
}

/// Negate a [`CompiledExpr`], pushing negation into atomic leaves where exact.
fn negate_expr(expr: CompiledExpr) -> CompiledExpr {
    match expr {
        CompiledExpr::True => CompiledExpr::False,
        CompiledExpr::False => CompiledExpr::True,
        CompiledExpr::Atom(PrefixAtom::Text(id)) => CompiledExpr::Atom(PrefixAtom::NotText(id)),
        CompiledExpr::Atom(PrefixAtom::NotText(id)) => CompiledExpr::Atom(PrefixAtom::Text(id)),
        CompiledExpr::Atom(PrefixAtom::KindEq(word)) => {
            CompiledExpr::Atom(PrefixAtom::KindNe(word))
        }
        CompiledExpr::Atom(PrefixAtom::KindNe(word)) => {
            CompiledExpr::Atom(PrefixAtom::KindEq(word))
        }
        CompiledExpr::Atom(PrefixAtom::KindIn(words)) => {
            CompiledExpr::Atom(PrefixAtom::KindNotIn(words))
        }
        CompiledExpr::Atom(PrefixAtom::KindNotIn(words)) => {
            CompiledExpr::Atom(PrefixAtom::KindIn(words))
        }
        CompiledExpr::Not(inner) => *inner,
        other @ (CompiledExpr::Atom(PrefixAtom::SpanRegex(_))
        | CompiledExpr::And(_)
        | CompiledExpr::Or(_)) => CompiledExpr::Not(Box::new(other)),
    }
}

/// Combine two [`CompiledExpr`] values with logical AND, flattening nested conjunctions.
/// When `preserve_fault_shape == Present`, `True`/`False` operands are kept inside `And` so an
/// enclosing `Or` does not collapse to a bare kind atom past `native_tables::materialize_bucket`.
pub(crate) fn and_expr(
    left: CompiledExpr,
    right: CompiledExpr,
    preserve_fault_shape: Presence,
) -> CompiledExpr {
    match (left, right) {
        (CompiledExpr::False, _) | (_, CompiledExpr::False)
            if preserve_fault_shape == Presence::Absent =>
        {
            CompiledExpr::False
        }
        (CompiledExpr::True, other) | (other, CompiledExpr::True)
            if preserve_fault_shape == Presence::Absent =>
        {
            other
        }
        (CompiledExpr::And(mut lhs), CompiledExpr::And(rhs)) => {
            lhs.extend(rhs);
            CompiledExpr::And(lhs)
        }
        (CompiledExpr::And(mut lhs), other) => {
            lhs.push(other);
            CompiledExpr::And(lhs)
        }
        (other, CompiledExpr::And(mut rhs)) => {
            rhs.insert(0, other);
            CompiledExpr::And(rhs)
        }
        (lhs, rhs) => CompiledExpr::And(vec![lhs, rhs]),
    }
}

/// Combine two [`CompiledExpr`] values with logical OR, flattening nested disjunctions.
/// When `preserve_fault_shape == Present`, `False` branches are kept so `extract_kinds` does not
/// narrow past what `native_tables::materialize_bucket` scans on invalid-span trees.
fn or_expr(
    left: CompiledExpr,
    right: CompiledExpr,
    preserve_fault_shape: Presence,
) -> CompiledExpr {
    match (left, right) {
        (CompiledExpr::True, _) | (_, CompiledExpr::True) => CompiledExpr::True,
        (CompiledExpr::False, other) | (other, CompiledExpr::False)
            if preserve_fault_shape == Presence::Absent =>
        {
            other
        }
        (CompiledExpr::Or(mut lhs), CompiledExpr::Or(rhs)) => {
            lhs.extend(rhs);
            CompiledExpr::Or(lhs)
        }
        (CompiledExpr::Or(mut lhs), other) => {
            lhs.push(other);
            CompiledExpr::Or(lhs)
        }
        (other, CompiledExpr::Or(mut rhs)) => {
            rhs.insert(0, other);
            CompiledExpr::Or(rhs)
        }
        (lhs, rhs) => CompiledExpr::Or(vec![lhs, rhs]),
    }
}

/// Look up `(source, col)` in a [`PrefixColMap`] without allocating or cloning scalar AST nodes.
#[inline]
pub(crate) fn resolve_col_map(
    cols: PrefixColMap<'_>,
    source: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    col: ryo_table::ColumnNumber,
) -> Option<PrefixOutCol> {
    let Ok(idx) = usize::try_from(u32::from(col)) else {
        return None;
    };
    match cols {
        PrefixColMap::Single(slice) => (usize::from(source) == 0)
            .then(|| slice.get(idx).copied())
            .flatten(),
        PrefixColMap::Pair { left, right } => match usize::from(source) {
            0 => left.get(idx).copied(),
            1 => right.get(idx).copied(),
            _ => None,
        },
        PrefixColMap::Side {
            source: expected,
            cols: slice,
        } => (source == expected)
            .then(|| slice.get(idx).copied())
            .flatten(),
    }
}

/// Register paired with its resolved symbol column (`Kind`, `Text`, or `Field`).
pub(crate) struct RegSymbolCol {
    /// Target pattern register.
    pub reg: PrefixReg,
    /// Resolved symbol physical column (`Kind`, `Text`, or `Field`).
    pub col: PrefixPhysicalCol,
}

/// Resolve a `Scalar::Column(src, col, Symbol)` against `cols`, returning [`RegSymbolCol`].
pub(crate) fn resolve_any_symbol_col(
    scalar: &Scalar,
    cols: PrefixColMap<'_>,
) -> Option<RegSymbolCol> {
    let Scalar::Column(source, col, CellKind::Symbol) = scalar else {
        return None;
    };
    match resolve_col_map(cols, *source, *col)? {
        PrefixOutCol::Tree(
            reg,
            col @ (PrefixPhysicalCol::Kind | PrefixPhysicalCol::Text | PrefixPhysicalCol::Field),
        ) => Some(RegSymbolCol { reg, col }),
        PrefixOutCol::Tree(
            _,
            PrefixPhysicalCol::Id
            | PrefixPhysicalCol::File
            | PrefixPhysicalCol::Span
            | PrefixPhysicalCol::Ordinal,
        )
        | PrefixOutCol::Const(..)
        | PrefixOutCol::ConstText(_)
        | PrefixOutCol::ChildCount(..) => None,
    }
}

/// Resolve a `Scalar::Column(src, col, Symbol)` against `cols` for `target_reg`, returning `Kind` or `Text`.
fn resolve_symbol_col(
    scalar: &Scalar,
    target_reg: PrefixReg,
    cols: PrefixColMap<'_>,
) -> Option<PrefixPhysicalCol> {
    let resolved = resolve_any_symbol_col(scalar, cols)?;
    if resolved.reg != target_reg {
        return None;
    }
    match resolved.col {
        PrefixPhysicalCol::Kind | PrefixPhysicalCol::Text => Some(resolved.col),
        PrefixPhysicalCol::Field
        | PrefixPhysicalCol::Id
        | PrefixPhysicalCol::File
        | PrefixPhysicalCol::Span
        | PrefixPhysicalCol::Ordinal => None,
    }
}

/// Compile a `Member` or `MemberSet` over a `Kind` or `Text` column into a [`CompiledExpr`].
fn compile_membership(
    col: PrefixPhysicalCol,
    words: &[LiteralWord],
    membership: Membership,
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<CompiledExpr> {
    let inside = membership == Membership::Inside;
    if words.is_empty() {
        return Some(if inside {
            CompiledExpr::False
        } else {
            CompiledExpr::True
        });
    }
    match col {
        PrefixPhysicalCol::Kind => {
            let mut sorted: Vec<LiteralWord> = Vec::with_capacity(words.len());
            for &word in words {
                if word.0 == u64::MAX {
                    return None;
                }
                sorted.push(word);
            }
            sorted.sort_unstable();
            sorted.dedup();
            let atom = if inside {
                PrefixAtom::KindIn(sorted.into_boxed_slice())
            } else {
                PrefixAtom::KindNotIn(sorted.into_boxed_slice())
            };
            Some(CompiledExpr::Atom(atom))
        }
        PrefixPhysicalCol::Text => {
            let mut items: Vec<PrefixPatternBytes> = Vec::with_capacity(words.len());
            for &word in words {
                items.push(symbol_bytes(word, symbols)?);
            }
            items.sort_unstable();
            items.dedup();
            let boxed = items.into_boxed_slice();
            let (key, pred) = if inside {
                (PredKey::InSet(boxed.clone()), BytePredicate::InSet(boxed))
            } else {
                (
                    PredKey::NotInSet(boxed.clone()),
                    BytePredicate::NotInSet(boxed),
                )
            };
            let id = intern_predicate(compiler, key, pred)?;
            Some(CompiledExpr::Atom(PrefixAtom::Text(id)))
        }
        PrefixPhysicalCol::Id
        | PrefixPhysicalCol::File
        | PrefixPhysicalCol::Span
        | PrefixPhysicalCol::Ordinal
        | PrefixPhysicalCol::Field => None,
    }
}

/// Compile a pre-bound `Scalar::Test` over a `Text` column of `target_reg` into a [`CompiledExpr`].
fn compile_test(
    bound_cmp: &BoundComparison,
    subject: &Scalar,
    target_reg: PrefixReg,
    cols: PrefixColMap<'_>,
    compiler: &mut PrefixCompiler,
) -> Option<CompiledExpr> {
    if resolve_symbol_col(subject, target_reg, cols)? != PrefixPhysicalCol::Text {
        return None;
    }
    let (key, pred) = match bound_cmp.as_ref() {
        BoundPredicate::Prefix(bytes) => (
            PredKey::StartsWith(PrefixPatternBytes(bytes.0.clone())),
            BytePredicate::StartsWith(PrefixPatternBytes(bytes.0.clone())),
        ),
        BoundPredicate::Suffix(bytes) => (
            PredKey::EndsWith(PrefixPatternBytes(bytes.0.clone())),
            BytePredicate::EndsWith(PrefixPatternBytes(bytes.0.clone())),
        ),
        BoundPredicate::Regex(regex) => (
            PredKey::Regex(regex.as_str().into()),
            BytePredicate::Regex(regex.clone()),
        ),
        BoundPredicate::Globs(program) => {
            let compiled_pats: Box<[Box<str>]> = program
                .compiled
                .patterns()
                .iter()
                .map(|pat| pat.as_str().into())
                .collect();
            let interpreted: Box<[Box<str>]> = program
                .interpreted
                .iter()
                .map(|glob| glob.pattern.0.clone())
                .collect();
            (
                PredKey::Glob(compiled_pats, interpreted),
                BytePredicate::Glob(program.clone()),
            )
        }
        BoundPredicate::Natural(_)
        | BoundPredicate::Numeric(_)
        | BoundPredicate::Finite(_)
        | BoundPredicate::Successor(_) => return None,
    };
    let id = intern_predicate(compiler, key, pred)?;
    Some(CompiledExpr::Atom(PrefixAtom::Text(id)))
}

/// Compile a `Kind` or `Text` equality/inequality comparison into a [`CompiledExpr`].
fn compile_compare_scalar(
    op: Comparator,
    left: &Scalar,
    right: &Scalar,
    target_reg: PrefixReg,
    cols: PrefixColMap<'_>,
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<CompiledExpr> {
    let (col, word) = match (left, right) {
        (col_expr, Scalar::Value(CellKind::Symbol, literal))
        | (Scalar::Value(CellKind::Symbol, literal), col_expr) => (
            resolve_symbol_col(col_expr, target_reg, cols)?,
            LiteralWord(u64::from(*literal)),
        ),
        _ => return None,
    };
    if word.0 == u64::MAX {
        return None;
    }
    let eq = op == Comparator::Equal;
    match col {
        PrefixPhysicalCol::Kind => Some(CompiledExpr::Atom(if eq {
            PrefixAtom::KindEq(word)
        } else {
            PrefixAtom::KindNe(word)
        })),
        PrefixPhysicalCol::Text => {
            let bytes = symbol_bytes(word, symbols)?;
            let (key, pred) = if eq {
                (PredKey::Eq(bytes.clone()), BytePredicate::Eq(bytes))
            } else {
                (PredKey::Ne(bytes.clone()), BytePredicate::Ne(bytes))
            };
            let id = intern_predicate(compiler, key, pred)?;
            Some(CompiledExpr::Atom(PrefixAtom::Text(id)))
        }
        PrefixPhysicalCol::Id
        | PrefixPhysicalCol::File
        | PrefixPhysicalCol::Span
        | PrefixPhysicalCol::Ordinal
        | PrefixPhysicalCol::Field => None,
    }
}

/// Compile a `Select` scalar condition over register `target_reg` into a [`CompiledExpr`].
/// When `preserve_fault_shape == Present`, `Not(...)` and `Or(False, ...)` keep their exact
/// syntactic structure so `extract_kinds` matches `native_tables::materialize_bucket`'s span-fault
/// domain.
pub(crate) fn compile_reg_scalar(
    scalar: &Scalar,
    target_reg: PrefixReg,
    cols: PrefixColMap<'_>,
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
    preserve_fault_shape: Presence,
) -> Option<CompiledExpr> {
    match scalar {
        Scalar::Value(CellKind::Flag, word) => match u64::from(*word) {
            0 => Some(CompiledExpr::False),
            1 => Some(CompiledExpr::True),
            _ => None,
        },
        Scalar::And(left, right) => {
            let lhs = compile_reg_scalar(
                left,
                target_reg,
                cols,
                symbols,
                compiler,
                preserve_fault_shape,
            )?;
            let rhs = compile_reg_scalar(
                right,
                target_reg,
                cols,
                symbols,
                compiler,
                preserve_fault_shape,
            )?;
            Some(and_expr(lhs, rhs, preserve_fault_shape))
        }
        Scalar::Or(left, right) => {
            let lhs = compile_reg_scalar(
                left,
                target_reg,
                cols,
                symbols,
                compiler,
                preserve_fault_shape,
            )?;
            let rhs = compile_reg_scalar(
                right,
                target_reg,
                cols,
                symbols,
                compiler,
                preserve_fault_shape,
            )?;
            Some(or_expr(lhs, rhs, preserve_fault_shape))
        }
        Scalar::Not(inner) => {
            let inner_expr = compile_reg_scalar(
                inner,
                target_reg,
                cols,
                symbols,
                compiler,
                preserve_fault_shape,
            )?;
            if preserve_fault_shape == Presence::Present {
                Some(CompiledExpr::Not(Box::new(inner_expr)))
            } else {
                Some(negate_expr(inner_expr))
            }
        }
        Scalar::Compare(op @ (Comparator::Equal | Comparator::NotEqual), left, right) => {
            compile_compare_scalar(*op, left, right, target_reg, cols, symbols, compiler)
        }
        Scalar::Member(left, items, membership) => {
            let col = resolve_symbol_col(left, target_reg, cols)?;
            let mut words = Vec::with_capacity(items.len());
            for item in items {
                let Scalar::Value(CellKind::Symbol, word) = item else {
                    return None;
                };
                words.push(LiteralWord(u64::from(*word)));
            }
            compile_membership(col, &words, *membership, symbols, compiler)
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, membership) => {
            let col = resolve_symbol_col(left, target_reg, cols)?;
            compile_membership(col, &set.words, *membership, symbols, compiler)
        }
        Scalar::Test(bound_cmp, subject, _) => {
            compile_test(bound_cmp, subject, target_reg, cols, compiler)
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::MemberSet(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => None,
    }
}

/// Compile a `Select` scalar condition over register `PrefixReg(0)` into a [`CompiledExpr`].
pub(crate) fn compile_scalar(
    scalar: &Scalar,
    cols: &[PrefixOutCol],
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
    preserve_fault_shape: Presence,
) -> Option<CompiledExpr> {
    compile_reg_scalar(
        scalar,
        PrefixReg(0),
        PrefixColMap::Single(cols),
        symbols,
        compiler,
        preserve_fault_shape,
    )
}

/// Whether `expr` is a pure positive kind constraint matching `native_tables::materialize_bucket`.
fn is_pure_positive_kind(expr: &CompiledExpr) -> Presence {
    let matched = match expr {
        CompiledExpr::Atom(PrefixAtom::KindEq(_) | PrefixAtom::KindIn(_)) => true,
        CompiledExpr::Or(items) => {
            !items.is_empty()
                && items
                    .iter()
                    .all(|item| is_pure_positive_kind(item) == Presence::Present)
        }
        CompiledExpr::True
        | CompiledExpr::False
        | CompiledExpr::Not(_)
        | CompiledExpr::And(_)
        | CompiledExpr::Atom(
            PrefixAtom::Text(_)
            | PrefixAtom::NotText(_)
            | PrefixAtom::SpanRegex(_)
            | PrefixAtom::KindNe(_)
            | PrefixAtom::KindNotIn(_),
        ) => false,
    };
    if matched {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Subtract negated kind atoms from `allowed` when base text span faults cannot be altered.
fn subtract_negated_kinds(items: &[CompiledExpr], allowed: &mut Vec<LiteralWord>) {
    for item in items {
        match item {
            CompiledExpr::Atom(PrefixAtom::KindNe(word)) => {
                allowed.retain(|entry| entry != word);
            }
            CompiledExpr::Atom(PrefixAtom::KindNotIn(words)) => {
                allowed.retain(|entry| words.binary_search(entry).is_err());
            }
            CompiledExpr::True
            | CompiledExpr::False
            | CompiledExpr::Not(_)
            | CompiledExpr::And(_)
            | CompiledExpr::Or(_)
            | CompiledExpr::Atom(
                PrefixAtom::Text(_)
                | PrefixAtom::NotText(_)
                | PrefixAtom::SpanRegex(_)
                | PrefixAtom::KindEq(_)
                | PrefixAtom::KindIn(_),
            ) => {}
        }
    }
}

/// Extract the finite positive kind constraint implied by `expr`.
pub(crate) fn extract_kinds(expr: &CompiledExpr, reads_base_text: Presence) -> KindConstraint {
    match expr {
        CompiledExpr::Atom(PrefixAtom::KindEq(word)) => KindConstraint::Only(vec![*word]),
        CompiledExpr::Atom(PrefixAtom::KindIn(words)) => KindConstraint::Only(words.to_vec()),
        CompiledExpr::And(items) => {
            let mut acc = KindConstraint::Any;
            for item in items {
                let next = extract_kinds(item, reads_base_text);
                acc = match (acc, next) {
                    (KindConstraint::Any, other) | (other, KindConstraint::Any) => other,
                    (KindConstraint::Only(lhs), KindConstraint::Only(rhs)) => KindConstraint::Only(
                        lhs.into_iter()
                            .filter(|word| rhs.binary_search(word).is_ok())
                            .collect(),
                    ),
                };
            }
            if reads_base_text == Presence::Absent
                && let KindConstraint::Only(mut allowed) = acc
            {
                subtract_negated_kinds(items, &mut allowed);
                KindConstraint::Only(allowed)
            } else {
                acc
            }
        }
        CompiledExpr::Or(items) => {
            if reads_base_text == Presence::Present
                && !items
                    .iter()
                    .all(|item| is_pure_positive_kind(item) == Presence::Present)
            {
                return KindConstraint::Any;
            }
            let mut merged: Vec<LiteralWord> = Vec::new();
            for item in items {
                let KindConstraint::Only(words) = extract_kinds(item, reads_base_text) else {
                    return KindConstraint::Any;
                };
                merged.extend(words);
            }
            merged.sort_unstable();
            merged.dedup();
            KindConstraint::Only(merged)
        }
        CompiledExpr::True
        | CompiledExpr::False
        | CompiledExpr::Not(_)
        | CompiledExpr::Atom(
            PrefixAtom::Text(_)
            | PrefixAtom::NotText(_)
            | PrefixAtom::SpanRegex(_)
            | PrefixAtom::KindNe(_)
            | PrefixAtom::KindNotIn(_),
        ) => KindConstraint::Any,
    }
}

/// Whether a top-level kind atom is already guaranteed by CSR dispatch over `required_kinds`.
fn is_redundant_kind_atom(atom: &PrefixAtom, required_kinds: &[LiteralWord]) -> Presence {
    if required_kinds.is_empty() {
        return Presence::Absent;
    }
    let redundant = match atom {
        PrefixAtom::KindEq(word) => required_kinds == [*word],
        PrefixAtom::KindIn(words) => required_kinds
            .iter()
            .all(|word| words.binary_search(word).is_ok()),
        PrefixAtom::KindNe(word) => required_kinds.binary_search(word).is_err(),
        PrefixAtom::KindNotIn(words) => required_kinds
            .iter()
            .all(|word| words.binary_search(word).is_err()),
        PrefixAtom::Text(_) | PrefixAtom::NotText(_) | PrefixAtom::SpanRegex(_) => false,
    };
    if redundant {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Drop top-level kind atoms already guaranteed by CSR dispatch over `required_kinds`.
pub(crate) fn simplify_for_kinds(
    expr: CompiledExpr,
    required_kinds: &[LiteralWord],
) -> Option<PrefixCondition> {
    match expr {
        CompiledExpr::True => Some(PrefixCondition::Always),
        CompiledExpr::False => None,
        CompiledExpr::Atom(atom) => {
            if is_redundant_kind_atom(&atom, required_kinds) == Presence::Present {
                Some(PrefixCondition::Always)
            } else {
                Some(PrefixCondition::All(Box::new([atom])))
            }
        }
        CompiledExpr::And(items) => {
            let mut remaining = Vec::with_capacity(items.len());
            let mut all_atoms = true;
            for item in items {
                match item {
                    CompiledExpr::True => {}
                    CompiledExpr::False => return None,
                    CompiledExpr::Atom(atom) => {
                        if is_redundant_kind_atom(&atom, required_kinds) == Presence::Absent {
                            remaining.push(CompiledExpr::Atom(atom));
                        }
                    }
                    other @ (CompiledExpr::Not(_) | CompiledExpr::And(_) | CompiledExpr::Or(_)) => {
                        all_atoms = false;
                        remaining.push(other);
                    }
                }
            }
            if remaining.is_empty() {
                Some(PrefixCondition::Always)
            } else if all_atoms {
                let atoms: Vec<PrefixAtom> = remaining
                    .into_iter()
                    .filter_map(|item| match item {
                        CompiledExpr::Atom(atom) => Some(atom),
                        CompiledExpr::True
                        | CompiledExpr::False
                        | CompiledExpr::Not(_)
                        | CompiledExpr::And(_)
                        | CompiledExpr::Or(_) => None,
                    })
                    .collect();
                Some(PrefixCondition::All(atoms.into_boxed_slice()))
            } else {
                let mut exprs = Vec::with_capacity(remaining.len());
                for item in remaining {
                    exprs.push(into_prefix_expr(item)?);
                }
                Some(PrefixCondition::Tree(PrefixExpr::And(
                    exprs.into_boxed_slice(),
                )))
            }
        }
        other @ (CompiledExpr::Not(_) | CompiledExpr::Or(_)) => {
            Some(PrefixCondition::Tree(into_prefix_expr(other)?))
        }
    }
}

/// Inspect whether a [`PrefixCondition`] needs element `text` bytes and/or raw `span` bytes.
pub(crate) fn condition_needs(cond: &PrefixCondition) -> ConditionNeeds {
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

/// Evaluate one [`BytePredicate`] directly against a raw byte slice (zero dictionary interning).
#[inline]
pub(crate) fn eval_predicate(pred: &BytePredicate, text: TextBytes<'_>) -> PredicateOutcome {
    let bytes: &[u8] = text.into();
    let matched = match pred {
        BytePredicate::Eq(target) => bytes == target.0.as_ref(),
        BytePredicate::Ne(target) => bytes != target.0.as_ref(),
        BytePredicate::InSet(set) => in_byte_set(set, text) == Presence::Present,
        BytePredicate::NotInSet(set) => in_byte_set(set, text) == Presence::Absent,
        BytePredicate::StartsWith(prefix) => bytes.starts_with(prefix.0.as_ref()),
        BytePredicate::EndsWith(suffix) => bytes.ends_with(suffix.0.as_ref()),
        BytePredicate::Regex(regex) => regex.is_match(bytes),
        BytePredicate::Glob(program) => {
            return crate::compare::concepts::glob_matching::service::holds(program, text);
        }
    };
    if matched {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}

/// Check membership of `text` in a sorted unique byte-slice set.
#[inline]
fn in_byte_set(set: &[PrefixPatternBytes], text: TextBytes<'_>) -> Presence {
    let bytes: &[u8] = text.into();
    let found = if set.len() <= 8 {
        set.iter().any(|item| item.0.as_ref() == bytes)
    } else {
        set.binary_search_by(|item| item.0.as_ref().cmp(bytes))
            .is_ok()
    };
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}
