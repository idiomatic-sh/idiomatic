//! Filter conditions, scalar operand typing, function arity, and closed vocabulary checks.
use super::interface::ConditionsServicePort;
use crate::expansion::constants::TRUTH_WORDS;
use crate::lower::types::WrittenText;
use crate::typing::concepts::checks::service as checks;
use crate::typing::constants::{
    ARITY_AT_LEAST_TWO, ARITY_ONE, ARTICLE_A, ARTICLE_AN, FN_CAMEL, FN_CONCAT, FN_KEBAB, FN_LOWER,
    FN_PASCAL, FN_SNAKE, SEP_COMMA_SPACE, TEST_MATCHES,
};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    Article, ColumnKey, JoinSideAlias, KindCompat, OperandKind, OperandMatch, SideColumn,
    TypingState,
};
use instrumentation::Instruments;
use ryo_operators::SourceAlias;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{
    Condition, Filter, ParameterType, WrittenApplied, WrittenFunction, WrittenOperand, WrittenTest,
};
use ryo_table::table::types::{CellKind, Count};

/// Validate filters and infer scalar operand kinds.
#[derive(Debug)]
pub(super) struct ConditionTypingService<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
}

impl<'i, I: Instruments> ConditionTypingService<'i, I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Check a conjunction, recursively handling alternatives within the same observation.
    fn check_branch(
        &self,
        state: &TypingState<'_>,
        conditions: &[Condition],
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<(), TypingError> {
        for condition in conditions {
            match condition {
                Condition::Test(filter) => {
                    self.check_filter(state, filter, fields, sides, known_aliases)?;
                }
                Condition::Not(_) => {
                    return Err(TypingError::NegatedCondition { span: state.span });
                }
                Condition::Any(branches) => {
                    for branch in branches {
                        self.check_branch(state, branch, fields, sides, known_aliases)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Type one `Filter` comparison (including closed vocabulary words and literal regex parsing).
    fn check_filter(
        &self,
        state: &TypingState<'_>,
        filter: &Filter,
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<(), TypingError> {
        let left_kind = self.type_operand(state, &filter.left, fields, sides, known_aliases)?;
        let right_kind = self.type_operand(state, &filter.right, fields, sides, known_aliases)?;
        if let Some(place) = [left_kind, right_kind]
            .iter()
            .position(|&kind| is_text_operand(kind) == OperandMatch::Differs)
        {
            let argument = Count::from(place + 1);
            match filter.test {
                WrittenTest::NaturalLessThan => {
                    return Err(TypingError::NaturalLtNotText {
                        argument,
                        span: filter.span,
                    });
                }
                WrittenTest::StartsWith => {
                    return Err(TypingError::StartsWithNotText {
                        argument,
                        span: filter.span,
                    });
                }
                WrittenTest::Matches => {
                    return Err(TypingError::NotText {
                        function: WrittenText::from(TEST_MATCHES.to_owned()),
                        argument,
                        span: filter.span,
                    });
                }
                WrittenTest::EndsWith => {
                    return Err(TypingError::EndsWithNotText {
                        argument,
                        span: filter.span,
                    });
                }
                WrittenTest::Equal
                | WrittenTest::NotEqual
                | WrittenTest::LessThan
                | WrittenTest::LessThanOrEqual
                | WrittenTest::GreaterThan
                | WrittenTest::GreaterThanOrEqual
                | WrittenTest::FloatTextGreaterThanOrEqual
                | WrittenTest::NumericGreaterThanOrEqual
                | WrittenTest::IntegerSuccessor
                | WrittenTest::In
                | WrittenTest::NotIn
                | WrittenTest::GlobAny
                | WrittenTest::NotGlobAny => {}
            }
        }
        let flag_word = matches!(filter.test, WrittenTest::Equal | WrittenTest::NotEqual)
            && (is_flag_literal_pair(left_kind, &filter.right) == OperandMatch::Matches
                || is_flag_literal_pair(right_kind, &filter.left) == OperandMatch::Matches);
        if operands_compatible(filter.test, left_kind, right_kind) == KindCompat::Incompatible
            && !flag_word
        {
            return Err(TypingError::KindMismatch { span: filter.span });
        }
        if matches!(filter.test, WrittenTest::Equal | WrittenTest::NotEqual) {
            check_closed_word(state, filter, fields, sides, known_aliases)?;
        }
        if filter.test == WrittenTest::Matches
            && let WrittenOperand::Text(pattern) = &filter.right
        {
            let pat: &str = ryo_ql_syntax::written_literal_text(pattern).into();
            drop(regex_automata::util::syntax::parse(pat).map_err(|err| {
                TypingError::InvalidRegex {
                    reason: WrittenText::from(err.to_string()),
                    span: filter.span,
                }
            })?);
        }
        Ok(())
    }
}

impl<I: Instruments> ConditionsServicePort for ConditionTypingService<'_, I> {
    /// Type every condition in a `where` clause (preserving `NegatedCondition` on judge).
    fn check_conditions(
        &self,
        state: &TypingState<'_>,
        conditions: &[Condition],
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<(), TypingError> {
        if conditions.is_empty() {
            return Ok(());
        }
        let point = concat!(module_path!(), stringify!(::check_conditions)).into();
        self.instruments.measure(point, || {
            self.check_branch(state, conditions, fields, sides, known_aliases)
        })
    }

    /// Resolve an operand's kind.
    fn type_operand(
        &self,
        state: &TypingState<'_>,
        operand: &WrittenOperand,
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<OperandKind, TypingError> {
        match operand {
            WrittenOperand::Column(col_ref) => {
                if col_ref.alias == SourceAlias::Unwritten
                    && TRUTH_WORDS.contains(&col_ref.column.as_ref())
                {
                    return Ok(OperandKind::Text);
                }
                let column =
                    checks::resolve_col_ref(state.span, col_ref, fields, sides, known_aliases)?;
                Ok(OperandKind::Column(column.kind))
            }
            WrittenOperand::Parameter(param) => {
                let param_name: &str = ryo_ql_syntax::written_parameter_text(param).into();
                let declared = state
                    .query
                    .parameters
                    .iter()
                    .find(|decl| decl.name.as_ref() == param_name)
                    .ok_or_else(|| TypingError::UnknownColumn {
                        name: WrittenText::from(param_name.to_owned()),
                        span: state.span,
                    })?;
                Ok(OperandKind::Parameter(declared.kind))
            }
            WrittenOperand::Text(_) => Ok(OperandKind::Text),
            WrittenOperand::Number(_) => Ok(OperandKind::Number),
            WrittenOperand::Function(applied) => {
                self.type_applied(state, applied, fields, sides, known_aliases)
            }
        }
    }

    /// Validate function arity and text-typed arguments.
    fn type_applied(
        &self,
        state: &TypingState<'_>,
        applied: &WrittenApplied,
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<OperandKind, TypingError> {
        let (name, takes, fits) = match applied.function {
            WrittenFunction::Concat => {
                (FN_CONCAT, ARITY_AT_LEAST_TWO, applied.arguments.len() >= 2)
            }
            WrittenFunction::Pascal => (FN_PASCAL, ARITY_ONE, applied.arguments.len() == 1),
            WrittenFunction::Camel => (FN_CAMEL, ARITY_ONE, applied.arguments.len() == 1),
            WrittenFunction::Snake => (FN_SNAKE, ARITY_ONE, applied.arguments.len() == 1),
            WrittenFunction::Kebab => (FN_KEBAB, ARITY_ONE, applied.arguments.len() == 1),
            WrittenFunction::Lower => (FN_LOWER, ARITY_ONE, applied.arguments.len() == 1),
        };
        if !fits {
            return Err(TypingError::FunctionArity {
                function: WrittenText::from(name.to_owned()),
                takes: WrittenText::from(takes.to_owned()),
                span: applied.span,
            });
        }
        for (place, arg) in applied.arguments.iter().enumerate() {
            let kind = self.type_operand(state, arg, fields, sides, known_aliases)?;
            if is_text_operand(kind) == OperandMatch::Differs {
                return Err(TypingError::NotText {
                    function: WrittenText::from(name.to_owned()),
                    argument: Count::from(place + 1),
                    span: applied.span,
                });
            }
        }
        Ok(OperandKind::Text)
    }
}

/// Check closed vocabulary membership for `col = "word"` or `"word" = col`.
fn check_closed_word(
    state: &TypingState<'_>,
    filter: &Filter,
    fields: &[ColumnDescription],
    sides: &[SideColumn<'_>],
    known_aliases: &[JoinSideAlias<'_>],
) -> Result<(), TypingError> {
    let (col_ref, word) = match (&filter.left, &filter.right) {
        (WrittenOperand::Column(col_item), WrittenOperand::Text(text_lit))
        | (WrittenOperand::Text(text_lit), WrittenOperand::Column(col_item)) => {
            let text: &str = ryo_ql_syntax::written_literal_text(text_lit).into();
            (col_item, text)
        }
        _ => return Ok(()),
    };
    let Ok(column) = checks::resolve_col_ref(state.span, col_ref, fields, sides, known_aliases)
    else {
        return Ok(());
    };
    let Vocabulary::Closed(block) = column.words else {
        return Ok(());
    };
    let Some(closed) = state.closed_words.get(&block) else {
        return Ok(());
    };
    if closed.words.iter().any(|&each| <&str>::from(each) == word) {
        return Ok(());
    }
    let owner: &str = closed.owner.into();
    let words = closed
        .words
        .iter()
        .map(|&each| <&str>::from(each))
        .collect::<Vec<_>>()
        .join(SEP_COMMA_SPACE);
    let col_name = column.name.as_ref();
    let article = indefinite_article(ColumnKey(col_name));
    Err(TypingError::UnknownWord {
        message: WrittenText::from(format!(
            "`{word}` is not {} {col_name} of {owner}; the {col_name}s are {words}",
            article.0
        )),
        span: filter.span,
    })
}

/// Report whether an operand kind is text-compatible.
const fn is_text_operand(kind: OperandKind) -> OperandMatch {
    if matches!(
        kind,
        OperandKind::Column(CellKind::Symbol | CellKind::File)
            | OperandKind::Text
            | OperandKind::Parameter(ParameterType::Text)
    ) {
        OperandMatch::Matches
    } else {
        OperandMatch::Differs
    }
}

/// Report whether an operand kind is numeric-compatible.
const fn is_number_operand(kind: OperandKind) -> OperandMatch {
    if matches!(
        kind,
        OperandKind::Column(CellKind::Number)
            | OperandKind::Number
            | OperandKind::Parameter(ParameterType::Number)
    ) {
        OperandMatch::Matches
    } else {
        OperandMatch::Differs
    }
}

/// Report whether a flag column is compared against `"true"` or `"false"`.
fn is_flag_literal_pair(side: OperandKind, other: &WrittenOperand) -> OperandMatch {
    let matched = side == OperandKind::Column(CellKind::Flag)
        && matches!(
            other,
            WrittenOperand::Text(lit) if {
                let text: &str = ryo_ryoql::ryo_ql_syntax::service::written_literal_text(lit).into();
                TRUTH_WORDS.contains(&text)
            }
        );
    if matched {
        OperandMatch::Matches
    } else {
        OperandMatch::Differs
    }
}

/// Report whether two operand kinds are compatible under `test`.
fn operands_compatible(test: WrittenTest, left: OperandKind, right: OperandKind) -> KindCompat {
    let num = |kind| is_number_operand(kind) == OperandMatch::Matches;
    let txt = |kind| is_text_operand(kind) == OperandMatch::Matches;
    let ok = match test {
        WrittenTest::Equal | WrittenTest::NotEqual => {
            (num(left) && num(right))
                || (txt(left) && txt(right))
                || (left == right && matches!(left, OperandKind::Column(_)))
                || matches!(
                    (left, right),
                    (
                        OperandKind::Column(CellKind::Flag),
                        OperandKind::Parameter(ParameterType::Flag)
                    ) | (
                        OperandKind::Parameter(ParameterType::Flag),
                        OperandKind::Column(CellKind::Flag)
                    )
                )
        }
        WrittenTest::LessThan
        | WrittenTest::LessThanOrEqual
        | WrittenTest::GreaterThan
        | WrittenTest::GreaterThanOrEqual => (num(left) && num(right)) || (txt(left) && txt(right)),
        WrittenTest::NumericGreaterThanOrEqual | WrittenTest::IntegerSuccessor => {
            (txt(left) || num(left)) && (txt(right) || num(right))
        }
        WrittenTest::NaturalLessThan
        | WrittenTest::FloatTextGreaterThanOrEqual
        | WrittenTest::StartsWith
        | WrittenTest::Matches
        | WrittenTest::EndsWith => txt(left) && txt(right),
        WrittenTest::In | WrittenTest::NotIn => {
            (num(left) && right == OperandKind::Parameter(ParameterType::Numbers))
                || (txt(left) && right == OperandKind::Parameter(ParameterType::Texts))
        }
        WrittenTest::GlobAny | WrittenTest::NotGlobAny => {
            txt(left) && (txt(right) || right == OperandKind::Parameter(ParameterType::Texts))
        }
    };
    if ok {
        KindCompat::Compatible
    } else {
        KindCompat::Incompatible
    }
}

/// Return `"an"` for vowel-leading column names, else `"a"`.
fn indefinite_article(word: ColumnKey<'_>) -> Article {
    if matches!(
        word.0.bytes().next(),
        Some(b'a' | b'e' | b'i' | b'o' | b'u' | b'A' | b'E' | b'I' | b'O' | b'U')
    ) {
        Article(ARTICLE_AN)
    } else {
        Article(ARTICLE_A)
    }
}
