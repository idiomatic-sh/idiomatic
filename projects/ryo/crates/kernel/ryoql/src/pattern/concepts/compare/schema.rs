//! Pure `TryFrom` parsers for `param` declarations, Stage-1 `extract`, `where` disjunction groups, and Stage-2 `compare` clauses.
use crate::pattern::concepts::expressions::schema::{ParsedComparison, ParsedValue};
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{ConsumedMark, ConsumedOperator, Punctuation, TrimmedSpace};
use crate::pattern::types::{
    ParamDefinition, ParamType, WrittenCompareBinding, WrittenCompareClause,
    WrittenCompareEmitField, WrittenComparePredicate, WrittenDistinctSpec, WrittenEmitColumn,
    WrittenExtractColumn, WrittenOptionalPredicate, WrittenOrBranches,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

/// Proof that one expected reserved word was consumed at the cursor.
struct ConsumedKeyword;

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, Terminal)> for ConsumedKeyword
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, expected): (&mut QueryCursor<'_>, &T, Terminal),
    ) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        let mut probe = *cursor;
        let Ok(word) = tokens.word(&mut probe) else {
            return Err(cursor.position);
        };
        if word.0 != expected.0 {
            return Err(cursor.position);
        }
        *cursor = probe;
        Ok(Self)
    }
}

/// One bare identifier or double-quoted name consumed at the cursor.
struct ConsumedName(WordText);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedName
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        match tokens.name_or_string(cursor) {
            Ok(word) => Ok(Self(WordText(word.0.into()))),
            Err(..) => Err(cursor.position),
        }
    }
}

/// One bare identifier consumed at the cursor.
struct ConsumedWord(WordText);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedWord
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        match tokens.word(cursor) {
            Ok(word) => Ok(Self(WordText(word.0.into()))),
            Err(..) => Err(cursor.position),
        }
    }
}

/// Parsed `param <name>: <type>` declaration (before its trailing `;`).
pub(in crate::pattern) struct ParsedParamDecl(pub(in crate::pattern) ParamDefinition);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedParamDecl
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedWord(name) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(':')))?;
        let param_type = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::TEXT)).is_ok() {
            ParamType::Text
        } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::NUMBER_TYPE)).is_ok() {
            ParamType::Number
        } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::LIST)).is_ok() {
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('<')))?;
            let elem_type = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::TEXT))
                .is_ok()
            {
                ParamType::TextList
            } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::NUMBER_TYPE)).is_ok()
            {
                ParamType::NumberList
            } else {
                return Err(cursor.position);
            };
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('>')))?;
            elem_type
        } else {
            return Err(cursor.position);
        };
        Ok(Self(ParamDefinition { name, param_type }))
    }
}

/// Parsed `<relation> (col1 = expr1, col2 = expr2, ...)` payload of an `extract` clause.
pub(in crate::pattern) struct ParsedExtractBody {
    /// Target relation name.
    pub(in crate::pattern) relation: WordText,
    /// Ordered projected columns.
    pub(in crate::pattern) columns: Vec<WrittenExtractColumn>,
}

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedExtractBody
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedName(relation) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
        let mut columns = Vec::with_capacity(4);
        loop {
            let ConsumedName(col_name) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('=')))?;
            let ParsedValue(col_value) = ParsedValue::try_from((&mut *cursor, tokens))?;
            columns.push(WrittenExtractColumn {
                name: col_name,
                value: col_value,
            });
            if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                break;
            }
            if <&str>::from(TrimmedSpace::from(&mut *cursor).0).starts_with(')') {
                break;
            }
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        Ok(Self { relation, columns })
    }
}

/// Whether the active branch inside `(branch1 or branch2)` opened with `(`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BranchParen {
    /// Plain conjunction branch.
    Open,
    /// Parenthesized conjunction branch `(c1 and c2)`.
    Wrapped,
}

/// Parsed parenthesized disjunction `(branch1 or branch2)` where each branch is a conjunction.
pub(in crate::pattern) struct ParsedOrGroup(pub(in crate::pattern) WrittenOrBranches);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedOrGroup
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut branches = Vec::with_capacity(2);
        let mut current = Vec::with_capacity(2);
        let mut paren = BranchParen::Open;
        let mut branch_saved = *cursor;
        loop {
            if current.is_empty() {
                branch_saved = *cursor;
                if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
                    paren = BranchParen::Wrapped;
                } else {
                    paren = BranchParen::Open;
                }
            }
            match ParsedComparison::try_from((&mut *cursor, tokens)) {
                Ok(ParsedComparison(comp)) => {
                    current.push(comp);
                }
                Err(err) => {
                    if paren == BranchParen::Wrapped {
                        *cursor = branch_saved;
                        current.clear();
                        paren = BranchParen::Open;
                        current.push(ParsedComparison::try_from((&mut *cursor, tokens))?.0);
                    } else {
                        return Err(err);
                    }
                }
            }
            if ConsumedKeyword::try_from((&mut *cursor, tokens, words::AND)).is_ok() {
                continue;
            }
            if paren == BranchParen::Wrapped {
                if ConsumedMark::try_from((&mut *cursor, Punctuation(')'))).is_err() {
                    *cursor = branch_saved;
                    current.clear();
                    paren = BranchParen::Open;
                    current.push(ParsedComparison::try_from((&mut *cursor, tokens))?.0);
                    if ConsumedKeyword::try_from((&mut *cursor, tokens, words::AND)).is_ok() {
                        continue;
                    }
                }
                paren = BranchParen::Open;
            }
            branches.push(std::mem::take(&mut current));
            if ConsumedKeyword::try_from((&mut *cursor, tokens, words::OR)).is_err() {
                break;
            }
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        if branches.len() < 2 {
            return Err(cursor.position);
        }
        Ok(Self(WrittenOrBranches(branches)))
    }
}

/// Parsed `<alias> in <relation>` binding.
struct ParsedCompareBinding(WrittenCompareBinding);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareBinding
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedWord(alias) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let ConsumedKeyword = ConsumedKeyword::try_from((&mut *cursor, tokens, words::IN))?;
        let ConsumedName(relation) = ConsumedName::try_from((&mut *cursor, tokens))?;
        Ok(Self(WrittenCompareBinding { alias, relation }))
    }
}

/// Pending enclosing construct on the iterative Stage-2 `compare` predicate parser stack.
enum PredFrame<'i> {
    /// Pending `and` left-hand side.
    And(WrittenComparePredicate),
    /// Pending `or` left-hand side.
    Or(WrittenComparePredicate),
    /// Inside `not exists (binding where <pred>)`.
    NotExists(WrittenCompareBinding),
    /// Inside `exists (binding where <pred>)`.
    Exists(WrittenCompareBinding),
    /// Inside `count (binding [distinct col] where <pred>) <op> <rhs>`.
    Count {
        /// Inner relation binding.
        binding: WrittenCompareBinding,
        /// All rows vs distinct column.
        distinct: WrittenDistinctSpec,
    },
    /// Speculative parenthesized predicate `(<pred>)` with backtrack cursor for tuple comparisons.
    Paren {
        /// Cursor positioned at the opening `(` in case this is a tuple comparison `(a, b) = ...`.
        saved: QueryCursor<'i>,
    },
}

/// Next transition in the iterative Stage-2 boolean predicate parser.
enum PredStep {
    /// Parse the next predicate atom or open a nested quantifier/paren frame.
    Enter,
    /// Unwind stack frames to the nearest speculative `Paren` frame after an atom parse failure.
    UnwindToParen(ByteOffset),
    /// Fold a completed predicate into pending `and`/`or` or close an enclosing frame.
    AfterAtom(WrittenComparePredicate),
    /// Completed top-level predicate.
    Done(WrittenComparePredicate),
}

/// Explicit-stack Stage-2 boolean predicate parser (zero recursion).
struct PredParser<'a, 'i, T> {
    /// Active byte cursor over the query text.
    cursor: &'a mut QueryCursor<'i>,
    /// Shared lexical token reader.
    tokens: &'a T,
    /// Pending quantifier, paren, and boolean operator frames.
    stack: Vec<PredFrame<'i>>,
}

/// Whether a specialized predicate atom (`count` or `cyclic`) matched at the cursor.
enum SpecialAtom {
    /// Matched and produced the next parser transition.
    Matched(PredStep),
    /// Neither `count(` nor `cyclic(` was present.
    Absent,
}

impl<T> PredParser<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse `count(...)` or `cyclic(...)` predicate atoms when present at the cursor.
    fn try_enter_count_or_cyclic(&mut self) -> Result<SpecialAtom, ByteOffset> {
        let mut count_probe = *self.cursor;
        if ConsumedKeyword::try_from((&mut count_probe, self.tokens, words::COUNT)).is_ok()
            && ConsumedMark::try_from((&mut count_probe, Punctuation('('))).is_ok()
        {
            *self.cursor = count_probe;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *self.cursor, self.tokens))?;
            let distinct =
                if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::DISTINCT))
                    .is_ok()
                {
                    WrittenDistinctSpec::DistinctColumn(
                        ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
                    )
                } else {
                    WrittenDistinctSpec::AllRows
                };
            if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::WHERE)).is_ok() {
                self.stack.push(PredFrame::Count { binding, distinct });
                return Ok(SpecialAtom::Matched(PredStep::Enter));
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
            let ConsumedOperator(operator) =
                ConsumedOperator::try_from((&mut *self.cursor, words::INLINE_OPS))?;
            let ParsedValue(rhs) = ParsedValue::try_from((&mut *self.cursor, self.tokens))?;
            return Ok(SpecialAtom::Matched(PredStep::AfterAtom(
                WrittenComparePredicate::Count {
                    binding,
                    distinct,
                    predicate: WrittenOptionalPredicate::Unconditional,
                    operator: operator.to_owned().into(),
                    rhs,
                },
            )));
        }
        let mut cyclic_probe = *self.cursor;
        if ConsumedKeyword::try_from((&mut cyclic_probe, self.tokens, words::CYCLIC)).is_ok()
            && ConsumedMark::try_from((&mut cyclic_probe, Punctuation('('))).is_ok()
        {
            *self.cursor = cyclic_probe;
            let ConsumedName(edge_relation) =
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(',')))?;
            let ConsumedName(src_column) =
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(',')))?;
            let ConsumedName(dst_column) =
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(',')))?;
            let ParsedValue(from_expr) = ParsedValue::try_from((&mut *self.cursor, self.tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(',')))?;
            let ParsedValue(to_expr) = ParsedValue::try_from((&mut *self.cursor, self.tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
            return Ok(SpecialAtom::Matched(PredStep::AfterAtom(
                WrittenComparePredicate::Cyclic {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    to_expr,
                },
            )));
        }
        Ok(SpecialAtom::Absent)
    }

    /// Parse the next predicate atom or push a nested quantifier/paren frame.
    fn enter(&mut self) -> Result<PredStep, ByteOffset> {
        let mut not_probe = *self.cursor;
        if ConsumedKeyword::try_from((&mut not_probe, self.tokens, words::NOT)).is_ok()
            && ConsumedKeyword::try_from((&mut not_probe, self.tokens, words::EXISTS)).is_ok()
        {
            *self.cursor = not_probe;
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation('(')))?;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *self.cursor, self.tokens))?;
            if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::WHERE)).is_ok() {
                self.stack.push(PredFrame::NotExists(binding));
                return Ok(PredStep::Enter);
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
            return Ok(PredStep::AfterAtom(WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            }));
        }
        let mut exists_probe = *self.cursor;
        if ConsumedKeyword::try_from((&mut exists_probe, self.tokens, words::EXISTS)).is_ok()
            && ConsumedMark::try_from((&mut exists_probe, Punctuation('('))).is_ok()
        {
            *self.cursor = exists_probe;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *self.cursor, self.tokens))?;
            if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::WHERE)).is_ok() {
                self.stack.push(PredFrame::Exists(binding));
                return Ok(PredStep::Enter);
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
            return Ok(PredStep::AfterAtom(WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            }));
        }
        if let SpecialAtom::Matched(next) = self.try_enter_count_or_cyclic()? {
            return Ok(next);
        }
        let saved = *self.cursor;
        if ConsumedMark::try_from((&mut *self.cursor, Punctuation('('))).is_ok() {
            self.stack.push(PredFrame::Paren { saved });
            return Ok(PredStep::Enter);
        }
        match ParsedComparison::try_from((&mut *self.cursor, self.tokens)) {
            Ok(ParsedComparison(comp)) => {
                Ok(PredStep::AfterAtom(WrittenComparePredicate::Compare(comp)))
            }
            Err(err) => Ok(PredStep::UnwindToParen(err)),
        }
    }

    /// Fold a completed predicate into pending `and`/`or` or close an enclosing frame.
    fn after_atom(&mut self, mut expr: WrittenComparePredicate) -> Result<PredStep, ByteOffset> {
        if let Some(top) = self.stack.pop() {
            match top {
                PredFrame::And(lhs) => {
                    expr = WrittenComparePredicate::And(Box::new(lhs), Box::new(expr));
                }
                other @ (PredFrame::Or(_)
                | PredFrame::NotExists(_)
                | PredFrame::Exists(_)
                | PredFrame::Count { .. }
                | PredFrame::Paren { .. }) => self.stack.push(other),
            }
        }
        if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::AND)).is_ok() {
            self.stack.push(PredFrame::And(expr));
            return Ok(PredStep::Enter);
        }
        if let Some(top) = self.stack.pop() {
            match top {
                PredFrame::Or(lhs) => {
                    expr = WrittenComparePredicate::Or(Box::new(lhs), Box::new(expr));
                }
                other @ (PredFrame::And(_)
                | PredFrame::NotExists(_)
                | PredFrame::Exists(_)
                | PredFrame::Count { .. }
                | PredFrame::Paren { .. }) => self.stack.push(other),
            }
        }
        if ConsumedKeyword::try_from((&mut *self.cursor, self.tokens, words::OR)).is_ok() {
            self.stack.push(PredFrame::Or(expr));
            return Ok(PredStep::Enter);
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(PredStep::Done(expr));
        };
        match frame {
            PredFrame::NotExists(binding) => {
                let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                Ok(PredStep::AfterAtom(WrittenComparePredicate::NotExists {
                    binding,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                }))
            }
            PredFrame::Exists(binding) => {
                let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                Ok(PredStep::AfterAtom(WrittenComparePredicate::Exists {
                    binding,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                }))
            }
            PredFrame::Count { binding, distinct } => {
                let ConsumedMark = ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                let ConsumedOperator(operator) =
                    ConsumedOperator::try_from((&mut *self.cursor, words::INLINE_OPS))?;
                let ParsedValue(rhs) = ParsedValue::try_from((&mut *self.cursor, self.tokens))?;
                Ok(PredStep::AfterAtom(WrittenComparePredicate::Count {
                    binding,
                    distinct,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                    operator: operator.to_owned().into(),
                    rhs,
                }))
            }
            PredFrame::Paren { saved } => {
                let mut close_probe = *self.cursor;
                let closed_at_boundary =
                    if ConsumedMark::try_from((&mut close_probe, Punctuation(')'))).is_ok() {
                        let rest = <&str>::from(TrimmedSpace::from(&mut close_probe).0);
                        let mut and_probe = close_probe;
                        let mut or_probe = close_probe;
                        rest.is_empty()
                            || rest.starts_with([';', ')'])
                            || ConsumedKeyword::try_from((&mut and_probe, self.tokens, words::AND))
                                .is_ok()
                            || ConsumedKeyword::try_from((&mut or_probe, self.tokens, words::OR))
                                .is_ok()
                    } else {
                        false
                    };
                if closed_at_boundary {
                    *self.cursor = close_probe;
                    Ok(PredStep::AfterAtom(expr))
                } else {
                    *self.cursor = saved;
                    let ParsedComparison(comp) =
                        ParsedComparison::try_from((&mut *self.cursor, self.tokens))?;
                    Ok(PredStep::AfterAtom(WrittenComparePredicate::Compare(comp)))
                }
            }
            PredFrame::And(lhs) => Ok(PredStep::AfterAtom(WrittenComparePredicate::And(
                Box::new(lhs),
                Box::new(expr),
            ))),
            PredFrame::Or(lhs) => Ok(PredStep::AfterAtom(WrittenComparePredicate::Or(
                Box::new(lhs),
                Box::new(expr),
            ))),
        }
    }
}

/// Parsed `or`/`and`-precedence boolean predicate tree using an explicit stack (zero recursion).
struct ParsedComparePredicate(WrittenComparePredicate);

impl<'i, T> TryFrom<(&mut QueryCursor<'i>, &T)> for ParsedComparePredicate
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'i>, &T)) -> Result<Self, Self::Error> {
        let mut parser = PredParser {
            cursor,
            tokens,
            stack: Vec::with_capacity(8),
        };
        let mut step = PredStep::Enter;
        loop {
            step = match step {
                PredStep::Enter => parser.enter()?,
                PredStep::UnwindToParen(err) => match parser.stack.pop() {
                    Some(PredFrame::Paren { saved }) => {
                        *parser.cursor = saved;
                        let ParsedComparison(comp) =
                            ParsedComparison::try_from((&mut *parser.cursor, parser.tokens))?;
                        PredStep::AfterAtom(WrittenComparePredicate::Compare(comp))
                    }
                    Some(_) => PredStep::UnwindToParen(err),
                    None => return Err(err),
                },
                PredStep::AfterAtom(expr) => parser.after_atom(expr)?,
                PredStep::Done(expr) => return Ok(Self(expr)),
            };
        }
    }
}

/// Parsed full `compare ... [where ...]; emit <alias>[.<col>] [(col = expr, ...)];` clause (after `compare`).
pub(in crate::pattern) struct ParsedCompareClause(pub(in crate::pattern) WrittenCompareClause);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareClause
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut bindings = vec![ParsedCompareBinding::try_from((&mut *cursor, tokens))?.0];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            bindings.push(ParsedCompareBinding::try_from((&mut *cursor, tokens))?.0);
        }
        let predicate = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::WHERE)).is_ok() {
            let ParsedComparePredicate(pred) =
                ParsedComparePredicate::try_from((&mut *cursor, tokens))?;
            WrittenOptionalPredicate::Predicate(Box::new(pred))
        } else {
            WrittenOptionalPredicate::Unconditional
        };
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(';')))?;
        let ConsumedKeyword = ConsumedKeyword::try_from((&mut *cursor, tokens, words::EMIT))?;
        let ConsumedWord(emit_alias) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let emit_column = if ConsumedMark::try_from((&mut *cursor, Punctuation('.'))).is_ok() {
            WrittenEmitColumn::Explicit(ConsumedName::try_from((&mut *cursor, tokens))?.0)
        } else {
            WrittenEmitColumn::Implicit
        };
        let mut emit_fields = Vec::with_capacity(4);
        if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
            loop {
                let ConsumedName(field_name) = ConsumedName::try_from((&mut *cursor, tokens))?;
                let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('=')))?;
                let ParsedValue(field_value) = ParsedValue::try_from((&mut *cursor, tokens))?;
                emit_fields.push(WrittenCompareEmitField {
                    name: field_name,
                    value: field_value,
                });
                if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                    break;
                }
                if <&str>::from(TrimmedSpace::from(&mut *cursor).0).starts_with(')') {
                    break;
                }
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(';')))?;
        Ok(Self(WrittenCompareClause {
            bindings,
            predicate,
            emit_alias,
            emit_column,
            emit_fields,
        }))
    }
}
