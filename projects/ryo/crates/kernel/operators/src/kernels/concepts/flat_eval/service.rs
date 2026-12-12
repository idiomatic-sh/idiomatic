//! Compile flattened `Scalar` predicates and projections into tight zero-recursion inner loops.
use super::schema::{
    FlatCheck, FlatChecks, FlatCol, FlatProj, FlatProjs, FlatRead, FlatVerdict, INLINE_FLAT,
    INLINE_TABLE_CURSORS, TableCursors,
};
use crate::compare::schema::ScalarCell;
use crate::compare::service::{MembershipHit, symbol_set_contains, verdict};
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar, WholeNumber};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowNumber, TableColumns};
use std::cmp::Ordering;

impl<C> TableCursors<C> {
    /// Borrow the opened column cursors as a contiguous slice.
    #[inline]
    pub(crate) fn as_slice(&self) -> &[C] {
        match self {
            Self::Empty => &[],
            Self::Inline { slots, len } => slots.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Wide(values) => values.as_slice(),
        }
    }
}

impl<C> AsRef<[C]> for TableCursors<C> {
    #[inline]
    fn as_ref(&self) -> &[C] {
        self.as_slice()
    }
}

/// Open every physical column cursor of `reader`, keeping up to `INLINE_TABLE_CURSORS` on the stack.
pub(crate) fn open_table_cursors<T>(
    reader: &T,
) -> Result<TableCursors<T::Cursor<'_>>, OperatorFault>
where
    T: TableColumns,
{
    let width = usize::from(reader.width());
    if width == 0 {
        return Ok(TableCursors::Empty);
    }
    if width <= INLINE_TABLE_CURSORS {
        let first = reader.column(ColumnNumber::from(0_u32));
        let mut slots = [first; INLINE_TABLE_CURSORS];
        for (idx, slot) in slots.iter_mut().enumerate().take(width).skip(1) {
            let col = u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?;
            *slot = reader.column(ColumnNumber::from(col));
        }
        return Ok(TableCursors::Inline {
            slots,
            len: Count::from(width),
        });
    }
    let mut wide = Vec::with_capacity(width);
    for idx in 0..width {
        let col = u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?;
        wide.push(reader.column(ColumnNumber::from(col)));
    }
    Ok(TableCursors::Wide(wide))
}

/// Read one cell word from borrowed table cursor slices.
#[inline]
pub(crate) fn read_table_cell<C>(
    columns: &[&[C]],
    rows: &[RowNumber],
    source: SourceOrdinal,
    column: ColumnNumber,
) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    let index =
        usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::MissingInput)?;
    let Some(cursor) = columns
        .get(usize::from(source))
        .and_then(|table| table.get(index))
    else {
        return Err(OperatorFault::MissingInput);
    };
    let Some(&row) = rows.get(usize::from(source)) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(cursor.at(row))
}

impl<'a, C> FlatChecks<'a, C> {
    /// Empty stack-inline check list (zero allocation).
    #[inline]
    pub(crate) fn empty() -> Self {
        Self {
            slots: [const { FlatCheck::AlwaysFails }; INLINE_FLAT],
            len: Count::from(0_usize),
            wide: Vec::new(),
        }
    }

    /// Wrap an owned `Vec<FlatCheck>` into a `FlatChecks`.
    #[inline]
    pub(crate) fn from_vec(wide: Vec<FlatCheck<'a, C>>) -> Self {
        Self {
            slots: [const { FlatCheck::AlwaysFails }; INLINE_FLAT],
            len: Count::from(0_usize),
            wide,
        }
    }

    /// Append one check, staying on the stack up to `INLINE_FLAT` entries.
    #[inline]
    pub(crate) fn push(&mut self, check: FlatCheck<'a, C>)
    where
        C: Copy,
    {
        if !self.wide.is_empty() {
            self.wide.push(check);
            return;
        }
        let idx = usize::from(self.len);
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = check;
            self.len = Count::from(idx + 1);
        } else {
            self.wide.reserve(INLINE_FLAT + 4);
            self.wide.extend_from_slice(&self.slots);
            self.wide.push(check);
            self.len = Count::from(0_usize);
        }
    }

    /// Borrow compiled checks as a contiguous slice.
    #[inline]
    pub(crate) fn as_slice(&self) -> &[FlatCheck<'a, C>] {
        if self.wide.is_empty() {
            self.slots.get(..usize::from(self.len)).unwrap_or(&[])
        } else {
            self.wide.as_slice()
        }
    }

    /// Whether at least one compiled check is stored.
    #[inline]
    pub(crate) fn state(&self) -> ryo_tree::Presence {
        if self.as_slice().is_empty() {
            ryo_tree::Presence::Absent
        } else {
            ryo_tree::Presence::Present
        }
    }
}

impl<'a, C> FlatProjs<'a, C> {
    /// Empty stack-inline projection list (zero allocation).
    #[inline]
    pub(crate) fn empty() -> Self {
        Self {
            slots: std::array::from_fn(|_| FlatProj::Value(CellWord::from(0_u64))),
            len: Count::from(0_usize),
            wide: Vec::new(),
        }
    }

    /// Wrap an owned `Vec<FlatProj>` into a `FlatProjs`.
    #[inline]
    pub(crate) fn from_vec(wide: Vec<FlatProj<'a, C>>) -> Self {
        Self {
            slots: std::array::from_fn(|_| FlatProj::Value(CellWord::from(0_u64))),
            len: Count::from(0_usize),
            wide,
        }
    }

    /// Append one projection, staying on the stack up to `INLINE_FLAT` entries.
    #[inline]
    pub(crate) fn push(&mut self, proj: FlatProj<'a, C>, total_hint: Count)
    where
        C: Copy,
    {
        if !self.wide.is_empty() {
            self.wide.push(proj);
            return;
        }
        let idx = usize::from(self.len);
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = proj;
            self.len = Count::from(idx + 1);
        } else {
            self.wide
                .reserve(usize::from(total_hint).max(INLINE_FLAT + 4));
            self.wide.extend_from_slice(&self.slots);
            self.wide.push(proj);
            self.len = Count::from(0_usize);
        }
    }

    /// Borrow compiled projections as a contiguous slice.
    #[inline]
    pub(crate) fn as_slice(&self) -> &[FlatProj<'a, C>] {
        if self.wide.is_empty() {
            self.slots.get(..usize::from(self.len)).unwrap_or(&[])
        } else {
            self.wide.as_slice()
        }
    }
}

/// Reverse an ordering comparator when swapping its operands.
const fn flip_op(op: Comparator) -> Comparator {
    match op {
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
        Comparator::Equal => Comparator::Equal,
        Comparator::NotEqual => Comparator::NotEqual,
    }
}

/// Apply an ordering comparator to a `std::cmp::Ordering`.
#[inline]
const fn ord_verdict(op: Comparator, ord: Ordering) -> FlatVerdict {
    let holds = match op {
        Comparator::Less => ord.is_lt(),
        Comparator::LessOrEqual => ord.is_le(),
        Comparator::Greater => ord.is_gt(),
        Comparator::GreaterOrEqual => ord.is_ge(),
        Comparator::Equal => ord.is_eq(),
        Comparator::NotEqual => ord.is_ne(),
    };
    if holds {
        FlatVerdict::Holds
    } else {
        FlatVerdict::Fails
    }
}

/// Resolve a pre-bound column accessor from `columns[source][col]`, hoisting contiguous slices.
pub(crate) fn flat_cursor<C, T>(
    columns: &[T],
    source: SourceOrdinal,
    col: ColumnNumber,
) -> Option<FlatCol<'_, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    let Ok(col_idx) = usize::try_from(u32::from(col)) else {
        return None;
    };
    let bound = columns.get(usize::from(source))?.as_ref().get(col_idx)?;
    Some(match bound.direct_slice() {
        ryo_table::DirectSlice::Contiguous(slice) => FlatCol::Slice(slice),
        ryo_table::DirectSlice::Translated => FlatCol::Cursor(bound),
    })
}

/// Resolve a pre-bound `FlatRead` from `columns[source][col]`.
#[inline]
fn flat_read<C, T>(columns: &[T], src: SourceOrdinal, col: ColumnNumber) -> Option<FlatRead<'_, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    Some(FlatRead {
        src,
        col: flat_cursor(columns, src, col)?,
    })
}

/// Read one cell word from a hoisted `FlatCol` accessor.
#[inline]
fn read_flat<C>(col: FlatCol<'_, C>, row: RowNumber) -> CellWord
where
    C: ColumnRead,
{
    match col {
        FlatCol::Slice(slice) => {
            let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
            slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into())
        }
        FlatCol::Cursor(cursor) => cursor.at(row),
    }
}

/// Compile a same-kind column-to-column comparison into a `FlatCheck`, if eligible.
fn compile_col_col<'a, C, T>(
    op: Comparator,
    left: &'a Scalar,
    right: &'a Scalar,
    columns: &'a [T],
) -> Option<FlatCheck<'a, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) = (left, right) else {
        return None;
    };
    if lk != rk {
        return None;
    }
    let lhs = flat_read(columns, *ls, *lc)?;
    let rhs = flat_read(columns, *rs, *rc)?;
    match op {
        Comparator::Equal => Some(FlatCheck::EqCC(lhs, rhs)),
        Comparator::NotEqual => Some(FlatCheck::NeCC(lhs, rhs)),
        Comparator::Less
        | Comparator::LessOrEqual
        | Comparator::Greater
        | Comparator::GreaterOrEqual => match lk {
            CellKind::Number => Some(FlatCheck::SignedCC(op, lhs, rhs)),
            CellKind::Node | CellKind::Span => Some(FlatCheck::UnsignedCC(op, lhs, rhs)),
            CellKind::Symbol | CellKind::File | CellKind::Flag => None,
        },
    }
}

/// Compile a same-kind column-to-constant comparison into a `FlatCheck`, if eligible.
fn compile_col_val<'a, C, T>(
    op: Comparator,
    left: &'a Scalar,
    right: &'a Scalar,
    columns: &'a [T],
) -> Option<FlatCheck<'a, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    for (col_side, val_side, norm_op) in [(left, right, op), (right, left, flip_op(op))] {
        let (Scalar::Column(src, col, ck), Scalar::Value(vk, val)) = (col_side, val_side) else {
            continue;
        };
        if ck != vk || u64::from(*val) == u64::MAX {
            continue;
        }
        let Some(read) = flat_read(columns, *src, *col) else {
            continue;
        };
        let eq_domain = matches!(
            ck,
            CellKind::Symbol | CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag
        );
        match norm_op {
            Comparator::Equal if eq_domain => return Some(FlatCheck::EqCK(read, *val)),
            Comparator::NotEqual if eq_domain => return Some(FlatCheck::NeCK(read, *val)),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => match ck {
                CellKind::Number => {
                    return Some(FlatCheck::SignedCK(
                        norm_op,
                        read,
                        WholeNumber::from(u64::from(*val).cast_signed()),
                    ));
                }
                CellKind::Node | CellKind::Span => {
                    return Some(FlatCheck::UnsignedCK(norm_op, read, *val));
                }
                CellKind::Symbol | CellKind::File | CellKind::Flag => {}
            },
            Comparator::Equal | Comparator::NotEqual => {}
        }
    }
    None
}

/// Compile one comparison `Scalar::Compare(op, left, right)` into a `FlatCheck`.
fn compile_compare<'a, C, T>(
    op: Comparator,
    left: &'a Scalar,
    right: &'a Scalar,
    original: &'a Scalar,
    columns: &'a [T],
) -> FlatCheck<'a, C>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    compile_col_col(op, left, right, columns)
        .or_else(|| compile_col_val(op, left, right, columns))
        .unwrap_or(FlatCheck::Fallback(original))
}

/// Compile a slice of flattened `Scalar` conjuncts into a `Vec<FlatCheck>`, eliding constant true terms.
pub(crate) fn compile_checks<'a, C, T>(
    preds: &[&'a Scalar],
    columns: &'a [T],
) -> Vec<FlatCheck<'a, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    let mut out = Vec::with_capacity(preds.len());
    for &pred in preds {
        match pred {
            Scalar::Value(kind, word) => {
                if verdict(ScalarCell(*kind, *word)) != PredicateOutcome::Holds {
                    out.push(FlatCheck::AlwaysFails);
                }
            }
            Scalar::Compare(op, left, right) => {
                out.push(compile_compare(*op, left, right, pred, columns));
            }
            Scalar::MemberSet(left, vk, set, membership) => {
                if let Scalar::Column(src, col, ck) = left.as_ref()
                    && ck == vk
                    && let Some(read) = flat_read(columns, *src, *col)
                {
                    out.push(match membership {
                        Membership::Inside => FlatCheck::InSet(read, set),
                        Membership::Outside => FlatCheck::NotInSet(read, set),
                        Membership::OutsidePresent => FlatCheck::NotEqSet(read, set),
                    });
                } else {
                    out.push(FlatCheck::Fallback(pred));
                }
            }
            Scalar::Column(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => out.push(FlatCheck::Fallback(pred)),
        }
    }
    out
}

/// Compile output projection expressions into pre-bound `FlatProj` descriptors.
pub(crate) fn compile_projections<'a, C, T>(
    values: &'a [Scalar],
    columns: &'a [T],
) -> Vec<FlatProj<'a, C>>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    let mut out = Vec::with_capacity(values.len());
    for expr in values {
        match expr {
            Scalar::Column(src, col, _) => {
                if let Some(bound_col) = flat_cursor(columns, *src, *col) {
                    out.push(FlatProj::Column {
                        src: *src,
                        col: bound_col,
                    });
                } else {
                    out.push(FlatProj::Fallback(expr));
                }
            }
            Scalar::Value(_, word) => out.push(FlatProj::Value(*word)),
            Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => out.push(FlatProj::Fallback(expr)),
        }
    }
    out
}

/// Read the row number for `src` from `rows`.
#[inline]
fn row_at(rows: &[RowNumber], src: SourceOrdinal) -> Result<RowNumber, OperatorFault> {
    let Some(&row) = rows.get(usize::from(src)) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(row)
}

/// Read one cell word using a pre-bound `FlatRead`.
#[inline]
fn read_cell<C>(read: FlatRead<'_, C>, rows: &[RowNumber]) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    Ok(read_flat(read.col, row_at(rows, read.src)?))
}

/// Evaluate all compiled `FlatCheck`s against `rows`, short-circuiting on the first failure.
#[inline]
pub(crate) fn eval_checks<C>(
    checks: &[FlatCheck<'_, C>],
    rows: &[RowNumber],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<FlatVerdict, OperatorFault>
where
    C: ColumnRead,
{
    for check in checks {
        let holds = match check {
            FlatCheck::EqCC(lhs, rhs) => {
                let lv = u64::from(read_cell(*lhs, rows)?);
                let rv = u64::from(read_cell(*rhs, rows)?);
                lv != u64::MAX && lv == rv
            }
            FlatCheck::NeCC(lhs, rhs) => {
                let lv = u64::from(read_cell(*lhs, rows)?);
                let rv = u64::from(read_cell(*rhs, rows)?);
                lv != rv || lv == u64::MAX
            }
            FlatCheck::EqCK(read, val) => read_cell(*read, rows)? == *val,
            FlatCheck::NeCK(read, val) => {
                let w = read_cell(*read, rows)?;
                u64::from(w) != u64::MAX && w != *val
            }
            FlatCheck::InSet(read, set) => {
                let w = read_cell(*read, rows)?;
                u64::from(w) != u64::MAX && symbol_set_contains(set, w) == MembershipHit::Present
            }
            FlatCheck::NotInSet(read, set) => {
                let w = read_cell(*read, rows)?;
                u64::from(w) == u64::MAX || symbol_set_contains(set, w) == MembershipHit::Absent
            }
            FlatCheck::NotEqSet(read, set) => {
                let w = read_cell(*read, rows)?;
                u64::from(w) != u64::MAX && symbol_set_contains(set, w) == MembershipHit::Absent
            }
            FlatCheck::SignedCC(op, lhs, rhs) => {
                let lv = u64::from(read_cell(*lhs, rows)?);
                let rv = u64::from(read_cell(*rhs, rows)?);
                lv != u64::MAX
                    && rv != u64::MAX
                    && ord_verdict(*op, lv.cast_signed().cmp(&rv.cast_signed()))
                        == FlatVerdict::Holds
            }
            FlatCheck::SignedCK(op, read, val) => {
                let word = u64::from(read_cell(*read, rows)?);
                word != u64::MAX
                    && ord_verdict(*op, word.cast_signed().cmp(&i64::from(*val)))
                        == FlatVerdict::Holds
            }
            FlatCheck::UnsignedCC(op, lhs, rhs) => {
                let lv = u64::from(read_cell(*lhs, rows)?);
                let rv = u64::from(read_cell(*rhs, rows)?);
                lv != u64::MAX
                    && rv != u64::MAX
                    && ord_verdict(*op, lv.cmp(&rv)) == FlatVerdict::Holds
            }
            FlatCheck::UnsignedCK(op, read, val) => {
                let word = u64::from(read_cell(*read, rows)?);
                word != u64::MAX
                    && ord_verdict(*op, word.cmp(&u64::from(*val))) == FlatVerdict::Holds
            }
            FlatCheck::AlwaysFails => false,
            FlatCheck::Fallback(expr) => verdict(eval(expr, rows)?) == PredicateOutcome::Holds,
        };
        if !holds {
            return Ok(FlatVerdict::Fails);
        }
    }
    Ok(FlatVerdict::Holds)
}

/// Evaluate one pre-bound `FlatProj` expression against `rows`.
#[inline]
pub(crate) fn eval_proj<C>(
    proj: &FlatProj<'_, C>,
    rows: &[RowNumber],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    match proj {
        FlatProj::Column { src, col } => Ok(read_flat(*col, row_at(rows, *src)?)),
        FlatProj::Value(word) => Ok(*word),
        FlatProj::Fallback(expr) => Ok(eval(expr, rows)?.1),
    }
}

/// Follow `path` down `Scalar::And` nodes from `root` to recover the original conjunct reference.
#[inline]
fn resolve_path(
    mut root: &Scalar,
    path: crate::kernels::concepts::select_plan::schema::ConjunctPath,
) -> Option<&Scalar> {
    for step in 0..path.depth {
        let Scalar::And(left, right) = root else {
            return None;
        };
        root = if ((path.bits >> step) & 1) == 0 {
            left
        } else {
            right
        };
    }
    Some(root)
}

/// Bind a compiled `MemberSet` check by borrowing `&SymbolSet` from `root` via `path`.
#[inline]
fn bind_member_set<'a, C>(
    membership: Membership,
    path: crate::kernels::concepts::select_plan::schema::ConjunctPath,
    src: SourceOrdinal,
    col: ColumnNumber,
    root: &'a Scalar,
    columns: &'a [&'a [C]],
) -> Option<FlatCheck<'a, C>>
where
    C: ColumnRead,
{
    let expr = resolve_path(root, path)?;
    let (Some(read), Scalar::MemberSet(_, _, set, _)) = (flat_read(columns, src, col), expr) else {
        return Some(FlatCheck::Fallback(expr));
    };
    Some(match membership {
        Membership::Inside => FlatCheck::InSet(read, set),
        Membership::Outside => FlatCheck::NotInSet(read, set),
        Membership::OutsidePresent => FlatCheck::NotEqSet(read, set),
    })
}

/// Bind one `CheckEntry` to opened `columns`, falling back to `FlatCheck::Fallback` if needed.
#[inline]
fn bind_one_check<'a, C>(
    entry: crate::kernels::concepts::select_plan::schema::CheckEntry,
    root: &'a Scalar,
    columns: &'a [&'a [C]],
) -> Option<FlatCheck<'a, C>>
where
    C: ColumnRead,
{
    use crate::kernels::concepts::select_plan::schema::{ColRef, CompiledCheckSpec};
    let fallback = || resolve_path(root, entry.path).map(FlatCheck::Fallback);
    let read = |target: ColRef| flat_read(columns, target.src, target.col);
    let pair = |lhs: ColRef, rhs: ColRef| read(lhs).zip(read(rhs));
    match entry.spec {
        CompiledCheckSpec::EqCC(lhs, rhs) => pair(lhs, rhs)
            .map(|(left, right)| FlatCheck::EqCC(left, right))
            .or_else(fallback),
        CompiledCheckSpec::NeCC(lhs, rhs) => pair(lhs, rhs)
            .map(|(left, right)| FlatCheck::NeCC(left, right))
            .or_else(fallback),
        CompiledCheckSpec::SignedCC(op, lhs, rhs) => pair(lhs, rhs)
            .map(|(left, right)| FlatCheck::SignedCC(op, left, right))
            .or_else(fallback),
        CompiledCheckSpec::UnsignedCC(op, lhs, rhs) => pair(lhs, rhs)
            .map(|(left, right)| FlatCheck::UnsignedCC(op, left, right))
            .or_else(fallback),
        CompiledCheckSpec::EqCK(target, val) => read(target)
            .map(|bound| FlatCheck::EqCK(bound, val))
            .or_else(fallback),
        CompiledCheckSpec::NeCK(target, val) => read(target)
            .map(|bound| FlatCheck::NeCK(bound, val))
            .or_else(fallback),
        CompiledCheckSpec::InSet(target) => bind_member_set(
            Membership::Inside,
            entry.path,
            target.src,
            target.col,
            root,
            columns,
        ),
        CompiledCheckSpec::NotInSet(target) => bind_member_set(
            Membership::Outside,
            entry.path,
            target.src,
            target.col,
            root,
            columns,
        ),
        CompiledCheckSpec::NotEqSet(target) => bind_member_set(
            Membership::OutsidePresent,
            entry.path,
            target.src,
            target.col,
            root,
            columns,
        ),
        CompiledCheckSpec::SignedCK(op, target, val) => read(target)
            .map(|bound| FlatCheck::SignedCK(op, bound, val))
            .or_else(fallback),
        CompiledCheckSpec::UnsignedCK(op, target, val) => read(target)
            .map(|bound| FlatCheck::UnsignedCK(op, bound, val))
            .or_else(fallback),
        CompiledCheckSpec::AlwaysFails => Some(FlatCheck::AlwaysFails),
        CompiledCheckSpec::Fallback => fallback(),
    }
}

/// Bind a slice of `CheckEntry`s to `columns` with zero heap allocation for `<= INLINE_FLAT` checks.
pub(crate) fn bind_checks<'a, C>(
    entries: &[crate::kernels::concepts::select_plan::schema::CheckEntry],
    root: &'a Scalar,
    columns: &'a [&'a [C]],
) -> FlatChecks<'a, C>
where
    C: ColumnRead,
{
    let mut out = FlatChecks::empty();
    for &entry in entries {
        if let Some(check) = bind_one_check(entry, root, columns) {
            out.push(check);
        }
    }
    out
}

/// Bind tagged single-source checks, skipping any already-enforced `bucket_col` or `pred_index`.
pub(crate) fn bind_tagged_checks<'a, C>(
    specs: &[crate::kernels::concepts::select_plan::schema::TaggedCheckSpec],
    skip_bucket: Option<ColumnNumber>,
    skip_pred_index: Option<Count>,
    root: &'a Scalar,
    columns: &'a [&'a [C]],
) -> FlatChecks<'a, C>
where
    C: ColumnRead,
{
    let mut out = FlatChecks::empty();
    for &tagged in specs {
        if skip_bucket.is_some() && tagged.bucket_col == skip_bucket {
            continue;
        }
        if skip_pred_index == Some(tagged.pred_index) {
            continue;
        }
        if let Some(check) = bind_one_check(tagged.entry, root, columns) {
            out.push(check);
        }
    }
    out
}

/// Bind tagged cross-source checks, eliding primary-key and/or `CellKind::File` equalities.
pub(crate) fn bind_cross_checks<'a, C>(
    specs: &[crate::kernels::concepts::select_plan::schema::CrossCheckSpec],
    elide_primary: ryo_tree::Presence,
    elide_file: ryo_tree::Presence,
    root: &'a Scalar,
    columns: &'a [&'a [C]],
) -> FlatChecks<'a, C>
where
    C: ColumnRead,
{
    use crate::kernels::concepts::select_plan::schema::CrossCheckKind;
    let mut out = FlatChecks::empty();
    for &spec in specs {
        let skip = match spec.kind {
            CrossCheckKind::General => false,
            CrossCheckKind::FileEq => elide_file == ryo_tree::Presence::Present,
            CrossCheckKind::PrimaryEq => elide_primary == ryo_tree::Presence::Present,
            CrossCheckKind::PrimaryFileEq => {
                elide_primary == ryo_tree::Presence::Present
                    || elide_file == ryo_tree::Presence::Present
            }
        };
        if !skip && let Some(check) = bind_one_check(spec.entry, root, columns) {
            out.push(check);
        }
    }
    out
}

/// Bind precompiled output projection specs with zero heap allocation for `<= INLINE_FLAT` outputs.
pub(crate) fn bind_projections<'a, C>(
    specs: &[crate::kernels::concepts::select_plan::schema::CompiledProjSpec],
    values: &'a [Scalar],
    columns: &'a [&'a [C]],
) -> FlatProjs<'a, C>
where
    C: ColumnRead,
{
    use crate::kernels::concepts::select_plan::schema::CompiledProjSpec;
    let mut out = FlatProjs::empty();
    for (idx, &spec) in specs.iter().enumerate() {
        let proj = match spec {
            CompiledProjSpec::Column { src, col } => flat_cursor(columns, src, col).map_or_else(
                || {
                    values.get(idx).map_or(
                        FlatProj::Value(CellWord::from(u64::MAX)),
                        FlatProj::Fallback,
                    )
                },
                |bound| FlatProj::Column { src, col: bound },
            ),
            CompiledProjSpec::Value(word) => FlatProj::Value(word),
            CompiledProjSpec::Fallback(expr_idx) => values.get(usize::from(expr_idx)).map_or(
                FlatProj::Value(CellWord::from(u64::MAX)),
                FlatProj::Fallback,
            ),
        };
        out.push(proj, Count::from(specs.len()));
    }
    out
}
