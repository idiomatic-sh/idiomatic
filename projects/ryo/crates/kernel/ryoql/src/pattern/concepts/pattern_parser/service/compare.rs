//! Iterative parsers for `param` declarations, Stage-1 `extract`, `where` disjunctions, and Stage-2 `compare`.

use super::super::types::{
    BranchParen, ParseStream, ParsedExtractBody, PredFrame, PredMachine, PredStep, SpecialAtom,
};
use crate::pattern::constants as words;
use crate::pattern::schema::Punctuation;
use crate::pattern::types::{
    ParamDefinition, ParamType, WrittenCompareBinding, WrittenCompareClause,
    WrittenCompareEmitField, WrittenComparePredicate, WrittenDistinctSpec, WrittenEmitColumn,
    WrittenExtractColumn, WrittenOptionalPredicate, WrittenOrBranches,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse a `param <name>: <type>` declaration (before its trailing `;`).
    pub(super) fn parse_param_decl(&mut self) -> Result<ParamDefinition, ByteOffset> {
        let name = self.consume_word()?;
        self.consume_mark(Punctuation(':'))?;
        let param_type = if self.consume_keyword(words::TEXT).is_ok() {
            ParamType::Text
        } else if self.consume_keyword(words::NUMBER_TYPE).is_ok() {
            ParamType::Number
        } else if self.consume_keyword(words::LIST).is_ok() {
            self.consume_mark(Punctuation('<'))?;
            let elem_type = if self.consume_keyword(words::TEXT).is_ok() {
                ParamType::TextList
            } else if self.consume_keyword(words::NUMBER_TYPE).is_ok() {
                ParamType::NumberList
            } else {
                return Err(self.offset());
            };
            self.consume_mark(Punctuation('>'))?;
            elem_type
        } else {
            return Err(self.offset());
        };
        Ok(ParamDefinition { name, param_type })
    }

    /// Parse `<relation> (col1 = expr1, col2 = expr2, ...)` payload of an `extract` clause.
    pub(super) fn parse_extract_body(&mut self) -> Result<ParsedExtractBody, ByteOffset> {
        let relation = self.consume_name()?;
        self.consume_mark(Punctuation('('))?;
        let mut columns = Vec::with_capacity(4);
        loop {
            let col_name = self.consume_name()?;
            self.consume_mark(Punctuation('='))?;
            let col_value = self.parse_value()?;
            columns.push(WrittenExtractColumn {
                name: col_name,
                value: col_value,
            });
            if self.consume_mark(Punctuation(',')).is_err() {
                break;
            }
            if <&str>::from(self.trim_space()).starts_with(')') {
                break;
            }
        }
        self.consume_mark(Punctuation(')'))?;
        Ok(ParsedExtractBody { relation, columns })
    }

    /// Parse a parenthesized disjunction `(branch1 or branch2)` where each branch is a conjunction.
    pub(super) fn parse_or_group(&mut self) -> Result<WrittenOrBranches, ByteOffset> {
        let mut branches = Vec::with_capacity(2);
        let mut current = Vec::with_capacity(2);
        let mut paren = BranchParen::Open;
        let mut branch_saved = self.cursor;
        loop {
            if current.is_empty() {
                branch_saved = self.cursor;
                paren = if self.consume_mark(Punctuation('(')).is_ok() {
                    BranchParen::Wrapped
                } else {
                    BranchParen::Open
                };
            }
            match self.parse_comparison() {
                Ok(comp) => current.push(comp),
                Err(err) => {
                    if paren == BranchParen::Wrapped {
                        self.cursor = branch_saved;
                        current.clear();
                        paren = BranchParen::Open;
                        current.push(self.parse_comparison()?);
                    } else {
                        return Err(err);
                    }
                }
            }
            if self.consume_keyword(words::AND).is_ok() {
                continue;
            }
            if paren == BranchParen::Wrapped {
                if self.consume_mark(Punctuation(')')).is_err() {
                    self.cursor = branch_saved;
                    current.clear();
                    paren = BranchParen::Open;
                    current.push(self.parse_comparison()?);
                    if self.consume_keyword(words::AND).is_ok() {
                        continue;
                    }
                }
                paren = BranchParen::Open;
            }
            branches.push(std::mem::take(&mut current));
            if self.consume_keyword(words::OR).is_err() {
                break;
            }
        }
        self.consume_mark(Punctuation(')'))?;
        if branches.len() < 2 {
            return Err(self.offset());
        }
        Ok(WrittenOrBranches(branches))
    }

    /// Parse `<alias> in <relation>`.
    pub(super) fn parse_compare_binding(&mut self) -> Result<WrittenCompareBinding, ByteOffset> {
        let alias = self.consume_word()?;
        self.consume_keyword(words::IN)?;
        let relation = self.consume_name()?;
        Ok(WrittenCompareBinding { alias, relation })
    }

    /// Parse an `or`/`and`-precedence boolean predicate tree using an explicit stack (zero recursion).
    pub(super) fn parse_compare_predicate(
        &mut self,
    ) -> Result<WrittenComparePredicate, ByteOffset> {
        let mut machine = PredMachine {
            stream: self,
            stack: Vec::with_capacity(8),
        };
        let mut step = PredStep::Enter;
        loop {
            step = match step {
                PredStep::Enter => machine.enter()?,
                PredStep::UnwindToParen(err) => match machine.stack.pop() {
                    Some(PredFrame::Paren { saved }) => {
                        machine.stream.cursor = saved;
                        let comp = machine.stream.parse_comparison()?;
                        PredStep::AfterAtom(WrittenComparePredicate::Compare(comp))
                    }
                    Some(_) => PredStep::UnwindToParen(err),
                    None => return Err(err),
                },
                PredStep::AfterAtom(expr) => machine.fold(expr)?,
                PredStep::Done(expr) => return Ok(expr),
            };
        }
    }

    /// Parse a full `compare ... [where ...]; emit <alias>[.<col>] [(col = expr, ...)];` clause (after `compare`).
    pub(super) fn parse_compare_clause(&mut self) -> Result<WrittenCompareClause, ByteOffset> {
        let mut bindings = vec![self.parse_compare_binding()?];
        while self.consume_mark(Punctuation(',')).is_ok() {
            bindings.push(self.parse_compare_binding()?);
        }
        let predicate = if self.consume_keyword(words::WHERE).is_ok() {
            WrittenOptionalPredicate::Predicate(Box::new(self.parse_compare_predicate()?))
        } else {
            WrittenOptionalPredicate::Unconditional
        };
        self.consume_mark(Punctuation(';'))?;
        self.consume_keyword(words::EMIT)?;
        let emit_alias = self.consume_word()?;
        let emit_column = if self.consume_mark(Punctuation('.')).is_ok() {
            WrittenEmitColumn::Explicit(self.consume_name()?)
        } else {
            WrittenEmitColumn::Implicit
        };
        let mut emit_fields = Vec::with_capacity(4);
        if self.consume_mark(Punctuation('(')).is_ok() {
            loop {
                let field_name = self.consume_name()?;
                self.consume_mark(Punctuation('='))?;
                let field_value = self.parse_value()?;
                emit_fields.push(WrittenCompareEmitField {
                    name: field_name,
                    value: field_value,
                });
                if self.consume_mark(Punctuation(',')).is_err() {
                    break;
                }
                if <&str>::from(self.trim_space()).starts_with(')') {
                    break;
                }
            }
            self.consume_mark(Punctuation(')'))?;
        }
        self.consume_mark(Punctuation(';'))?;
        Ok(WrittenCompareClause {
            bindings,
            predicate,
            emit_alias,
            emit_column,
            emit_fields,
        })
    }
}

impl<'i, T> PredMachine<'_, '_, 'i, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Try parsing a `count(...)` or `cyclic(...)` special predicate atom.
    fn try_special_atom(&mut self) -> Result<SpecialAtom, ByteOffset> {
        let count_saved = self.stream.cursor;
        if self.stream.consume_keyword(words::COUNT).is_ok()
            && self.stream.consume_mark(Punctuation('(')).is_ok()
        {
            let binding = self.stream.parse_compare_binding()?;
            let distinct = if self.stream.consume_keyword(words::DISTINCT).is_ok() {
                WrittenDistinctSpec::DistinctColumn(self.stream.consume_name()?)
            } else {
                WrittenDistinctSpec::AllRows
            };
            if self.stream.consume_keyword(words::WHERE).is_ok() {
                self.stack.push(PredFrame::Count { binding, distinct });
                return Ok(SpecialAtom::Matched(PredStep::Enter));
            }
            self.stream.consume_mark(Punctuation(')'))?;
            let operator = self.stream.consume_operator(words::INLINE_OPS)?;
            let rhs = self.stream.parse_value()?;
            return Ok(SpecialAtom::Matched(PredStep::AfterAtom(
                WrittenComparePredicate::Count {
                    binding,
                    distinct,
                    predicate: WrittenOptionalPredicate::Unconditional,
                    operator: operator.0.to_owned().into(),
                    rhs,
                },
            )));
        }
        self.stream.cursor = count_saved;
        let cyclic_saved = self.stream.cursor;
        if self.stream.consume_keyword(words::CYCLIC).is_ok()
            && self.stream.consume_mark(Punctuation('(')).is_ok()
        {
            let edge_relation = self.stream.consume_name()?;
            self.stream.consume_mark(Punctuation(','))?;
            let src_column = self.stream.consume_name()?;
            self.stream.consume_mark(Punctuation(','))?;
            let dst_column = self.stream.consume_name()?;
            self.stream.consume_mark(Punctuation(','))?;
            let from_expr = self.stream.parse_value()?;
            self.stream.consume_mark(Punctuation(','))?;
            let to_expr = self.stream.parse_value()?;
            self.stream.consume_mark(Punctuation(')'))?;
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
        self.stream.cursor = cyclic_saved;
        Ok(SpecialAtom::Absent)
    }

    /// Enter the next predicate atom or push a quantifier/paren frame.
    fn enter(&mut self) -> Result<PredStep, ByteOffset> {
        let not_saved = self.stream.cursor;
        if self.stream.consume_keyword(words::NOT).is_ok()
            && self.stream.consume_keyword(words::EXISTS).is_ok()
        {
            self.stream.consume_mark(Punctuation('('))?;
            let binding = self.stream.parse_compare_binding()?;
            if self.stream.consume_keyword(words::WHERE).is_ok() {
                self.stack.push(PredFrame::NotExists(binding));
                return Ok(PredStep::Enter);
            }
            self.stream.consume_mark(Punctuation(')'))?;
            return Ok(PredStep::AfterAtom(WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            }));
        }
        self.stream.cursor = not_saved;
        let exists_saved = self.stream.cursor;
        if self.stream.consume_keyword(words::EXISTS).is_ok()
            && self.stream.consume_mark(Punctuation('(')).is_ok()
        {
            let binding = self.stream.parse_compare_binding()?;
            if self.stream.consume_keyword(words::WHERE).is_ok() {
                self.stack.push(PredFrame::Exists(binding));
                return Ok(PredStep::Enter);
            }
            self.stream.consume_mark(Punctuation(')'))?;
            return Ok(PredStep::AfterAtom(WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            }));
        }
        self.stream.cursor = exists_saved;
        if let SpecialAtom::Matched(next) = self.try_special_atom()? {
            return Ok(next);
        }
        let saved = self.stream.cursor;
        if self.stream.consume_mark(Punctuation('(')).is_ok() {
            self.stack.push(PredFrame::Paren { saved });
            return Ok(PredStep::Enter);
        }
        match self.stream.parse_comparison() {
            Ok(comp) => Ok(PredStep::AfterAtom(WrittenComparePredicate::Compare(comp))),
            Err(err) => Ok(PredStep::UnwindToParen(err)),
        }
    }

    /// Fold a completed predicate into pending `and`/`or` or close an enclosing frame.
    fn fold(&mut self, mut expr: WrittenComparePredicate) -> Result<PredStep, ByteOffset> {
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
        if self.stream.consume_keyword(words::AND).is_ok() {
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
        if self.stream.consume_keyword(words::OR).is_ok() {
            self.stack.push(PredFrame::Or(expr));
            return Ok(PredStep::Enter);
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(PredStep::Done(expr));
        };
        self.close_frame(frame, expr)
    }

    /// Close one quantifier, parenthesized, or boolean frame around `expr`.
    fn close_frame(
        &mut self,
        frame: PredFrame<'i>,
        expr: WrittenComparePredicate,
    ) -> Result<PredStep, ByteOffset> {
        let next = match frame {
            PredFrame::NotExists(binding) => {
                self.stream.consume_mark(Punctuation(')'))?;
                PredStep::AfterAtom(WrittenComparePredicate::NotExists {
                    binding,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                })
            }
            PredFrame::Exists(binding) => {
                self.stream.consume_mark(Punctuation(')'))?;
                PredStep::AfterAtom(WrittenComparePredicate::Exists {
                    binding,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                })
            }
            PredFrame::Count { binding, distinct } => {
                self.stream.consume_mark(Punctuation(')'))?;
                let operator = self.stream.consume_operator(words::INLINE_OPS)?;
                let rhs = self.stream.parse_value()?;
                PredStep::AfterAtom(WrittenComparePredicate::Count {
                    binding,
                    distinct,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(expr)),
                    operator: operator.0.to_owned().into(),
                    rhs,
                })
            }
            PredFrame::Paren { saved } => {
                let closed_at_boundary = if self.stream.consume_mark(Punctuation(')')).is_ok() {
                    let close_end = self.stream.cursor;
                    let rest = <&str>::from(self.stream.trim_space());
                    let boundary = rest.is_empty()
                        || rest.starts_with([';', ')'])
                        || self.stream.consume_keyword(words::AND).is_ok()
                        || self.stream.consume_keyword(words::OR).is_ok();
                    self.stream.cursor = close_end;
                    boundary
                } else {
                    false
                };
                if closed_at_boundary {
                    PredStep::AfterAtom(expr)
                } else {
                    self.stream.cursor = saved;
                    let comp = self.stream.parse_comparison()?;
                    PredStep::AfterAtom(WrittenComparePredicate::Compare(comp))
                }
            }
            PredFrame::And(lhs) => {
                PredStep::AfterAtom(WrittenComparePredicate::And(Box::new(lhs), Box::new(expr)))
            }
            PredFrame::Or(lhs) => {
                PredStep::AfterAtom(WrittenComparePredicate::Or(Box::new(lhs), Box::new(expr)))
            }
        };
        Ok(next)
    }
}
