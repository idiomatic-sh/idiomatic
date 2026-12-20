//! Compile flattened `Scalar` predicates and projections into tight zero-recursion inner loops.
use super::interface::{FlatCompilerServicePort, FlatEvalServicePort};
use super::schema::{
    BranchTarget, ColumnBindingScope, ComparisonInputs, EmptySymbols, FlatCol, Instruction, Op,
    ProjectionPrograms, Register, ScalarProgram, ScanExtent, ScanFilter, SelectScanPlan,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar, SourceColumns};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnPredicate, ColumnWordsMatch, Conjuncts, Fallibility,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice};
use ryo_tree::tree_read::types::Presence;

/// Native flat compilation policy for one worker.
#[derive(Clone)]
pub(super) struct FlatEvalService<I, Columns = ()> {
    /// Observer supplied by the composing worker.
    kit: I,
    /// Open readers in source order, borrowed only during compilation.
    columns: Columns,
}
impl<I: Instruments> FlatEvalService<I> {
    /// Bind the observer before opening the source columns.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, columns: () }
    }
}
impl<I: Instruments> FlatEvalServicePort for FlatEvalService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.kit
    }
    type Compiler<'a, C: ColumnRead + 'a>
        = FlatEvalService<&'a I, &'a [SourceColumns<C>]>
    where
        Self: 'a;
}
impl<'a, I: Instruments, C: ColumnRead> From<(&'a FlatEvalService<I, ()>, &'a [SourceColumns<C>])>
    for FlatEvalService<&'a I, &'a [SourceColumns<C>]>
{
    fn from((worker, columns): (&'a FlatEvalService<I, ()>, &'a [SourceColumns<C>])) -> Self {
        Self {
            kit: &worker.kit,
            columns,
        }
    }
}

/// Whether `word` matches either empty-spelling symbol ID in `empty`.
fn is_empty_word(empty: EmptySymbols, word: CellWord) -> Presence {
    match empty {
        EmptySymbols::None => Presence::Absent,
        EmptySymbols::Single(single) => {
            if single == word {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        EmptySymbols::Pair { ordinary, absent } => {
            if ordinary == word || absent == word {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
    }
}

/// Whether `expr` compares or tests membership against an empty-spelling symbol literal.
fn touches_empty_symbol(expr: &Scalar, empty: EmptySymbols) -> Presence {
    let matched = match expr {
        Scalar::Compare(Comparator::Equal | Comparator::NotEqual, lhs, rhs) => {
            matches!(
                (lhs.as_ref(), rhs.as_ref()),
                (Scalar::Column(_, _, CellKind::Symbol), Scalar::Value(CellKind::Symbol, word))
                | (Scalar::Value(CellKind::Symbol, word), Scalar::Column(_, _, CellKind::Symbol))
                    if is_empty_word(empty, *word) == Presence::Present
            )
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, _) => {
            matches!(left.as_ref(), Scalar::Column(_, _, CellKind::Symbol))
                && set
                    .words
                    .iter()
                    .any(|word| is_empty_word(empty, CellWord::from(word.0)) == Presence::Present)
        }
        Scalar::Member(left, items, _) => matches!(
            left.as_ref(),
            Scalar::Column(_, _, CellKind::Symbol)
        ) && items.iter().any(
            |item| matches!(item, Scalar::Value(CellKind::Symbol, word) if is_empty_word(empty, *word) == Presence::Present),
        ),
        Scalar::Or(left, right) | Scalar::And(left, right) => {
            touches_empty_symbol(left, empty) == Presence::Present
                || touches_empty_symbol(right, empty) == Presence::Present
        }
        Scalar::Not(inner) => touches_empty_symbol(inner, empty) == Presence::Present,
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => false,
    };
    if matched {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl<'a, I: Instruments, C: ColumnRead> FlatCompilerServicePort<'a>
    for FlatEvalService<&'a I, &'a [SourceColumns<C>]>
{
    /// Choose effective candidates and compile residual checks, stripping constraints already
    /// guaranteed by `select_bucket` or `open_candidates`.
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr>
    where
        'a: 'expr,
    {
        let ScanFilter {
            authored,
            condition,
            input_count,
            extent,
            empty,
        } = filter;
        let is_single = usize::from(input_count) == 1;
        let skip_bucket_index = is_single
            && matches!(extent, ScanExtent::Bucket(b_col) if match authored {
                Candidates::Literal { column, .. } | Candidates::Member { column, .. } => {
                    *column == b_col
                }
                Candidates::All | Candidates::Pair { .. } => false,
            });
        let candidates = if skip_bucket_index {
            &Candidates::All
        } else {
            authored
        };
        let pure = Fallibility::from(condition) == Fallibility::Pure;
        if !matches!(condition, Scalar::And(..)) {
            if pure
                && is_single
                && let ScanExtent::Bucket(b_col) = extent
                && !(matches!(empty, EmptySymbols::Pair { .. })
                    && touches_empty_symbol(condition, empty) == Presence::Present)
                && ColumnWordsMatch::from(ColumnPredicate(condition, 0.into(), b_col))
                    == ColumnWordsMatch::Matched
            {
                return SelectScanPlan {
                    candidates,
                    checks: ScalarProgram::default(),
                };
            }
            return SelectScanPlan {
                candidates,
                checks: self.compile_checks(&[condition]),
            };
        }
        let Conjuncts(mut conjuncts) = Conjuncts::from(condition);
        if pure
            && is_single
            && let ScanExtent::Bucket(b_col) = extent
        {
            let distinct_empty = matches!(empty, EmptySymbols::Pair { .. });
            conjuncts.retain(|conj| {
                (distinct_empty && touches_empty_symbol(conj, empty) == Presence::Present)
                    || ColumnWordsMatch::from(ColumnPredicate(conj, 0.into(), b_col))
                        != ColumnWordsMatch::Matched
            });
        }
        SelectScanPlan {
            candidates,
            checks: self.compile_checks(&conjuncts),
        }
    }

    /// Compile a slice of `Scalar` conjuncts into a single branch-target program.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> ScalarProgram<'expr>
    where
        'a: 'expr,
    {
        let mut out = ScalarProgram::default();

        for &pred in preds {
            out.conjunct(pred);
        }
        self.bind_columns(&mut out);
        out
    }

    fn compile_value<'expr>(&self, term: &'expr Scalar) -> ScalarProgram<'expr>
    where
        'a: 'expr,
    {
        let mut code = ScalarProgram::default();
        code.lower(ColumnBindingScope::Rows, term, Register(0));
        self.bind_columns(&mut code);
        code
    }
    /// Compile the output list in authored order.
    fn compile_projections<'expr>(&self, source: &'expr [Scalar]) -> ProjectionPrograms<'expr>
    where
        'a: 'expr,
    {
        let kit = self.kit;
        let point = concat!(module_path!(), stringify!(::compile_projections)).into();
        let start = kit.enter(point);
        let out = ProjectionPrograms(source.iter().map(|term| self.compile_value(term)).collect());
        kit.leave(
            start,
            &[MeasurementCount {
                name: stringify!(columns).into(),
                value: u64::try_from(out.len()).unwrap_or(u64::MAX).into(),
            }],
        );
        out
    }
}

impl<'a, I, C: ColumnRead> FlatEvalService<&I, &'a [SourceColumns<C>]> {
    /// Resolve direct storage once. Translated reads keep only their scan coordinates.
    fn bind_columns<'expr>(&self, code: &mut ScalarProgram<'expr>)
    where
        'a: 'expr,
    {
        let len = code.len();
        let instructions = if code.wide.is_empty() {
            code.slots.as_mut_slice()
        } else {
            code.wide.as_mut_slice()
        };
        for instruction in instructions.iter_mut().take(len) {
            let Op::Read(src, FlatCol::Translated(col), kind) = instruction.op else {
                continue;
            };
            let cursor = self
                .columns
                .get(usize::from(src))
                .and_then(|source| source.as_ref().get(col));
            instruction.op = match cursor {
                None => Op::Missing,
                Some(reader) => match reader.direct_slice() {
                    DirectSlice::Contiguous(slice) => Op::Read(src, FlatCol::Slice(slice), kind),
                    DirectSlice::Translated => continue,
                },
            };
        }
    }
}

impl<'a> From<(&'a Scalar, CellWord)> for ScalarProgram<'a> {
    fn from((term, file): (&'a Scalar, CellWord)) -> Self {
        let mut code = ScalarProgram::default();
        code.lower(ColumnBindingScope::File(file), term, Register(0));
        code
    }
}

impl<'a> ScalarProgram<'a> {
    /// Append an instruction, spilling the inline buffer once.
    fn emit(&mut self, dst: Register, op: Op<'a>) {
        let instr = Instruction { dst, op };
        if self.wide.is_empty() {
            let used = usize::from(self.len);
            if let Some(slot) = self.slots.get_mut(used) {
                *slot = instr;
                self.len = (used + 1).into();
                return;
            }
            self.wide.reserve(self.slots.len() * 2);
            self.wide.extend_from_slice(&self.slots);
        }
        self.wide.push(instr);
    }

    /// Resolve a forward branch to the next instruction.
    fn patch(&mut self, at: BranchTarget) {
        let end = BranchTarget(self.len());
        let code = if self.wide.is_empty() {
            self.slots.as_mut_slice()
        } else {
            self.wide.as_mut_slice()
        };
        if let Some(Instruction {
            op: Op::Branch(_, target) | Op::Match(_, target),
            ..
        }) = code.get_mut(at.0)
        {
            *target = end;
        }
    }

    /// Join another condition in authored order.
    fn conjunct(&mut self, term: &'a Scalar) {
        if let Scalar::Value(kind, word) = term
            && PredicateOutcome::from(ScalarCell(*kind, *word)) == PredicateOutcome::Holds
        {
            return;
        }
        if !self.is_empty() {
            self.emit(Register(0), Op::Require);
        }
        self.lower(ColumnBindingScope::Rows, term, Register(0));
    }

    /// Lower left to right. Each subtree uses registers at or above its destination.
    /// Siblings can reuse all temporaries except the result.
    fn lower(&mut self, binder: ColumnBindingScope, term: &'a Scalar, dst: Register) {
        let next = Register(dst.0 + 1);
        let op = match term {
            Scalar::Value(kind, word) => Op::Load(ScalarCell(*kind, *word)),
            Scalar::Column(src, col, kind) => match binder {
                ColumnBindingScope::File(file) => Op::Load(ScalarCell(*kind, file)),
                ColumnBindingScope::Rows => match usize::try_from(u32::from(*col)) {
                    Ok(index) => Op::Read(*src, FlatCol::Translated(index), *kind),
                    Err(_) => Op::Missing,
                },
            },
            Scalar::Compare(op, left, right) => {
                let inputs = if matches!(
                    (&**left, &**right),
                    (Scalar::Column(..), Scalar::Column(..))
                ) {
                    ComparisonInputs::Columns
                } else {
                    ComparisonInputs::Values
                };
                self.lower(binder, left, dst);
                self.lower(binder, right, next);
                Op::Compare(*op, inputs)
            }
            Scalar::And(left, right) | Scalar::Or(left, right) => {
                self.lower(binder, left, dst);
                let short = if matches!(term, Scalar::And(..)) {
                    PredicateOutcome::Fails
                } else {
                    PredicateOutcome::Holds
                };
                let branch = BranchTarget(self.len());
                self.emit(dst, Op::Branch(short, branch));
                self.lower(binder, right, dst);
                self.emit(dst, Op::Truth(PredicateOutcome::Holds));
                self.patch(branch);
                return;
            }
            Scalar::Not(inner) => {
                self.lower(binder, inner, dst);
                Op::Truth(PredicateOutcome::Fails)
            }
            Scalar::Member(subject, items, mode) => {
                self.lower(binder, subject, dst);
                let mut hits = Vec::with_capacity(items.len());
                for item in items {
                    self.lower(binder, item, next);
                    let site = BranchTarget(self.len());
                    hits.push(site);
                    self.emit(dst, Op::Match(*mode, site));
                }
                self.emit(dst, Op::Load(ScalarCell::from(*mode != Membership::Inside)));
                for site in hits {
                    self.patch(site);
                }
                return;
            }
            Scalar::MemberSet(subject, kind, set, mode) => {
                self.lower(binder, subject, dst);
                Op::Set(*kind, set, *mode)
            }
            Scalar::Test(test, subject, scope) => {
                self.lower(binder, subject, dst);
                Op::Test(test, *scope)
            }
            Scalar::RejectedPattern(pattern, reason, args) => {
                for arg in args {
                    self.lower(binder, arg, dst);
                }
                Op::Reject(pattern, reason)
            }
            Scalar::Call(function, args) => {
                // Row binding precedes operand evaluation. File binding follows it.
                let count = args.len().into();
                if matches!(binder, ColumnBindingScope::Rows) {
                    self.emit(dst, Op::Prepare(*function, count));
                }
                for (offset, arg) in args.iter().enumerate() {
                    self.lower(binder, arg, Register(dst.0 + offset));
                }
                if matches!(binder, ColumnBindingScope::File(_)) {
                    self.emit(dst, Op::Prepare(*function, count));
                }
                Op::Call(*function, count)
            }
        };
        self.emit(dst, op);
    }
}
