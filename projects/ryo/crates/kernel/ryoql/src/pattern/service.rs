//! Recursive descent over the shared RyoQL token reader.
use super::constants::{self as words, Terminal};
use super::interface::PatternServicePort;
use super::types::{
    CaptureName, ElementClass, InlineFactValue, InstructionSelector, MatchRule, NodeProperty,
    OccurrenceTest, PathQuery, PatternAxis, PatternDefinition, PatternEdge, PatternError,
    PatternHead, PatternLibrary, PatternPath, Quantifier, StepDefinition, SuppressionCall,
    WitnessSelection, WrapperStep, WrittenClause, WrittenComparison, WrittenExtent,
    WrittenOrBranches, WrittenPattern, WrittenSuppression, WrittenValue,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, QueryView, WordText};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;
use std::collections::BTreeMap;

/// Configured structural grammar.
pub(super) struct PatternService<T, I> {
    /// Shared lexical grammar.
    tokens: T,
    /// Imported declarations.
    library: PatternLibrary,
    /// Parser measurements.
    instruments: I,
}
/// Whether inline `where` accepts arbitrary `SyntaxProperty` fact predicates (nested shapes only;
/// root `where` lowers those into clause-level `conditions` so collection facts and span tests work).
#[derive(Clone, Copy, PartialEq, Eq)]
enum InlineFactMode {
    /// Inside a nested shape where clause-level `conditions` are unavailable.
    Allowed,
    /// At the root shape where clause-level `conditions` own general predicates.
    ClauseOnly,
}

impl<T, I> PatternService<T, I>
where
    I: Instruments,
{
    /// Bind the selected parser dependencies and instrumentation.
    pub(super) const fn new(tokens: T, library: PatternLibrary, instruments: I) -> Self {
        Self {
            tokens,
            library,
            instruments,
        }
    }
}

impl<T, I> PatternServicePort for PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            let mut cursor = QueryCursor {
                original: source,
                position: 0_usize.into(),
            };
            self.read_rule(&mut cursor)
        })
    }
}

/// A single delimiter in the structural grammar.
#[derive(Clone, Copy)]
struct Punctuation(char);
/// Skip whitespace without losing source coordinates.
fn read_space<'i>(cursor: &mut QueryCursor<'i>) -> QueryView<'i> {
    let text = <&str>::from(cursor.original);
    let rest = text.split_at(usize::from(cursor.position)).1.trim_start();
    cursor.position = (text.len() - rest.len()).into();
    rest.into()
}

/// Consume one punctuation mark or report the first non-space byte.
fn read_mark(cursor: &mut QueryCursor<'_>, mark: Punctuation) -> Result<(), ByteOffset> {
    let rest = <&str>::from(read_space(cursor));
    let _suffix = rest.strip_prefix(mark.0).ok_or(cursor.position)?;
    cursor.position = (usize::from(cursor.position) + mark.0.len_utf8()).into();
    Ok(())
}

impl<T, I> PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    /// Match a whole reserved word without consuming an identifier prefix.
    fn consume_keyword(
        &self,
        cursor: &mut QueryCursor<'_>,
        expected: Terminal,
    ) -> Result<(), ByteOffset> {
        let _space = read_space(cursor);
        let mut probe = *cursor;
        let Ok(word) = self.tokens.word(&mut probe) else {
            return Err(cursor.position);
        };
        if word.0 != expected.0 {
            return Err(cursor.position);
        }
        *cursor = probe;
        Ok(())
    }

    /// Retain a written identifier or quoted name.
    fn read_name(&self, cursor: &mut QueryCursor<'_>) -> Result<WordText, ByteOffset> {
        let _space = read_space(cursor);
        self.tokens
            .name_or_string(cursor)
            .map(|word| WordText(word.0.into()))
            .map_err(|_fault| cursor.position)
    }

    /// Bound nonnegative count or line.
    fn read_number(&self, cursor: &mut QueryCursor<'_>) -> Result<Integer, ByteOffset> {
        let _space = read_space(cursor);
        self.tokens.number(cursor).map_err(|_fault| cursor.position)
    }

    /// A nested shape, optionally prefixed by a capture and element class.
    fn read_tree(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenPattern, ByteOffset> {
        let mut conditions = Vec::new();
        let mut or_groups = Vec::new();
        let tree = self.read_shape(
            cursor,
            &mut conditions,
            &mut or_groups,
            InlineFactMode::Allowed,
        )?;
        if conditions.is_empty() && or_groups.is_empty() {
            Ok(tree)
        } else {
            Err(cursor.position)
        }
    }

    /// Match-level scalar comparisons may refer to any positive binding.
    fn read_shape(
        &self,
        cursor: &mut QueryCursor<'_>,
        conditions: &mut Vec<WrittenComparison>,
        or_groups: &mut Vec<WrittenOrBranches>,
        inline_facts: InlineFactMode,
    ) -> Result<WrittenPattern, ByteOffset> {
        let saved = *cursor;
        let bind = if let Ok(name) = self.read_name(cursor)
            && read_mark(cursor, Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            *cursor = saved;
            CaptureName::Anonymous
        };
        let class = if self.consume_keyword(cursor, words::TOKEN).is_ok() {
            ElementClass::Token
        } else if self.consume_keyword(cursor, words::ELEMENT).is_ok() {
            ElementClass::Element
        } else {
            let _node = self.consume_keyword(cursor, words::NODE);
            ElementClass::Node
        };
        let mut kinds = Vec::new();
        let head = if read_mark(cursor, Punctuation('@')).is_ok() {
            PatternHead::Reference(self.read_name(cursor)?)
        } else {
            let complement = self.consume_keyword(cursor, words::EXCEPT).is_ok();
            kinds.push(self.read_name(cursor)?);
            while read_mark(cursor, Punctuation('|')).is_ok() {
                kinds.push(self.read_name(cursor)?);
            }
            if complement {
                PatternHead::Except(kinds)
            } else {
                PatternHead::Kinds(kinds)
            }
        };
        let mut edges = Vec::new();
        if read_mark(cursor, Punctuation('{')).is_ok()
            && read_mark(cursor, Punctuation('}')).is_err()
        {
            loop {
                edges.push(self.read_edge(cursor)?);
                if read_mark(cursor, Punctuation('}')).is_ok() {
                    break;
                }
                read_mark(cursor, Punctuation(','))?;
            }
        }
        if self.consume_keyword(cursor, words::WITHIN).is_ok() {
            self.consume_keyword(cursor, words::NEAREST)?;
            edges.push(PatternEdge {
                axis: PatternAxis::Nearest,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                target: self.read_tree(cursor)?,
            });
        }
        let mut tree = WrittenPattern {
            bind,
            head,
            class,
            edges,
            properties: Vec::new(),
        };
        if self.consume_keyword(cursor, words::WHERE).is_ok() {
            loop {
                let mut local = *cursor;
                if let Ok(name) = self.read_name(&mut local)
                    && CaptureName::Named(name) == tree.bind
                    && read_mark(&mut local, Punctuation('.')).is_ok()
                    && let Ok(property) = self.read_property(&mut local, inline_facts)
                    && !<&str>::from(read_space(&mut local)).starts_with(['.', '+', '-', '('])
                {
                    *cursor = local;
                    tree.properties.push(property);
                } else {
                    let mut group_probe = *cursor;
                    if read_mark(&mut group_probe, Punctuation('(')).is_ok()
                        && let Ok(branches) = self.read_or_group(&mut group_probe)
                    {
                        *cursor = group_probe;
                        or_groups.push(branches);
                    } else {
                        conditions.push(self.read_comparison(cursor)?);
                    }
                }
                if self.consume_keyword(cursor, words::AND).is_err() {
                    break;
                }
            }
        }
        Ok(tree)
    }

    /// Read a parenthesized disjunction `(branch1 or branch2)` where each branch is a conjunction.
    fn read_or_group(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenOrBranches, ByteOffset> {
        let mut branches = Vec::new();
        loop {
            let mut probe = *cursor;
            let branch = if read_mark(&mut probe, Punctuation('(')).is_ok()
                && let Ok(conj) = self.read_conjunction(&mut probe)
                && read_mark(&mut probe, Punctuation(')')).is_ok()
            {
                *cursor = probe;
                conj
            } else {
                self.read_conjunction(cursor)?
            };
            branches.push(branch);
            if self.consume_keyword(cursor, words::OR).is_err() {
                break;
            }
        }
        read_mark(cursor, Punctuation(')'))?;
        if branches.len() < 2 {
            return Err(cursor.position);
        }
        Ok(WrittenOrBranches(branches))
    }

    /// Read one `and`-joined sequence of comparisons.
    fn read_conjunction(
        &self,
        cursor: &mut QueryCursor<'_>,
    ) -> Result<Vec<WrittenComparison>, ByteOffset> {
        let mut conj = vec![self.read_comparison(cursor)?];
        while self.consume_keyword(cursor, words::AND).is_ok() {
            conj.push(self.read_comparison(cursor)?);
        }
        Ok(conj)
    }

    /// Parse a bracketed list of exact string or word literals (`["a", "b"]`).
    fn read_word_set(&self, cursor: &mut QueryCursor<'_>) -> Result<Vec<WordText>, ByteOffset> {
        read_mark(cursor, Punctuation('['))?;
        let mut items = vec![self.read_name(cursor)?];
        while read_mark(cursor, Punctuation(',')).is_ok() {
            if read_mark(cursor, Punctuation(']')).is_ok() {
                return Ok(items);
            }
            items.push(self.read_name(cursor)?);
        }
        read_mark(cursor, Punctuation(']'))?;
        Ok(items)
    }

    /// Restrictions evaluated on one captured element.
    fn read_property(
        &self,
        cursor: &mut QueryCursor<'_>,
        inline_facts: InlineFactMode,
    ) -> Result<NodeProperty, ByteOffset> {
        let name = self.read_name(cursor)?;
        let mut probe = *cursor;
        let negated_in = self.consume_keyword(&mut probe, words::NOT).is_ok()
            && self.consume_keyword(&mut probe, words::IN).is_ok();
        if negated_in {
            *cursor = probe;
        }
        if negated_in || self.consume_keyword(cursor, words::IN).is_ok() {
            let values = self.read_word_set(cursor)?;
            return match (name.as_ref(), negated_in) {
                (n, true) if n == words::OP.0 => Ok(NodeProperty::OpNotIn(values)),
                (n, false) if n == words::OP.0 => Ok(NodeProperty::OpIn(values)),
                (n, true) if n == words::TEXT.0 || n == words::SOURCE.0 => {
                    Ok(NodeProperty::SourceNotIn(values))
                }
                (n, false) if n == words::TEXT.0 || n == words::SOURCE.0 => {
                    Ok(NodeProperty::SourceIn(values))
                }
                _ if inline_facts == InlineFactMode::Allowed => Ok(NodeProperty::Fact {
                    property: name,
                    operator: if negated_in {
                        [words::NOT.0, words::IN.0].join(words::SPACE).into()
                    } else {
                        words::IN.0.to_owned().into()
                    },
                    value: InlineFactValue::ByteSet(values),
                }),
                _ => Err(cursor.position),
            };
        }
        let mut affix_probe = *cursor;
        let neg_affix = self.consume_keyword(&mut affix_probe, words::NOT).is_ok();
        if self
            .consume_keyword(&mut affix_probe, words::STARTS_WITH)
            .is_ok()
        {
            *cursor = affix_probe;
            if name.as_ref() != words::TEXT.0 && name.as_ref() != words::SOURCE.0 {
                return Err(cursor.position);
            }
            let value = self.read_name(cursor)?;
            return Ok(if neg_affix {
                NodeProperty::NotStartsWith(value)
            } else {
                NodeProperty::StartsWith(value)
            });
        }
        let mut suffix_probe = *cursor;
        let neg_suffix = self.consume_keyword(&mut suffix_probe, words::NOT).is_ok();
        if self
            .consume_keyword(&mut suffix_probe, words::ENDS_WITH)
            .is_ok()
        {
            *cursor = suffix_probe;
            if name.as_ref() != words::TEXT.0 && name.as_ref() != words::SOURCE.0 {
                return Err(cursor.position);
            }
            let value = self.read_name(cursor)?;
            return Ok(if neg_suffix {
                NodeProperty::NotEndsWith(value)
            } else {
                NodeProperty::EndsWith(value)
            });
        }
        let rest = <&str>::from(read_space(cursor));
        let op = ["!=", "<=", ">=", "=", "<", ">"]
            .into_iter()
            .find(|tok| rest.starts_with(tok))
            .ok_or(cursor.position)?;
        cursor.position = (usize::from(cursor.position) + op.len()).into();
        if name.as_ref() == words::LINE_HEAD.0 {
            if op != "=" {
                return Err(cursor.position);
            }
            self.consume_keyword(cursor, words::YES)?;
            return Ok(NodeProperty::LineHead);
        }
        if name.as_ref() == words::LINE.0 {
            if op != "=" {
                return Err(cursor.position);
            }
            return Ok(NodeProperty::StartLine(self.read_number(cursor)?));
        }
        let after = <&str>::from(read_space(cursor));
        if after
            .as_bytes()
            .first()
            .is_some_and(|&b| b.is_ascii_digit() || b == b'-')
        {
            if inline_facts != InlineFactMode::Allowed
                || matches!(
                    name.as_ref(),
                    n if n == words::TEXT.0
                        || n == words::SOURCE.0
                        || n == words::OP.0
                        || n == words::MATCHES.0
                        || n == words::EXCLUDES.0
                        || n == words::CAPTURE.0
                )
            {
                return Err(cursor.position);
            }
            let number = self.read_number(cursor)?;
            return Ok(NodeProperty::Fact {
                property: name,
                operator: op.to_owned().into(),
                value: InlineFactValue::Number(number),
            });
        }
        let value = self.read_name(cursor)?;
        match (name.as_ref(), op) {
            (n, "=") if n == words::MATCHES.0 => Ok(NodeProperty::Matches(value)),
            (n, "=") if n == words::EXCLUDES.0 => Ok(NodeProperty::Excludes(value)),
            (n, "=") if n == words::CAPTURE.0 => Ok(NodeProperty::Capture(value)),
            (n, "=") if n == words::SOURCE.0 => Ok(NodeProperty::Source(value)),
            (n, "=") if n == words::TEXT.0 => Ok(NodeProperty::Text(value)),
            (n, "!=") if n == words::TEXT.0 || n == words::SOURCE.0 => {
                Ok(NodeProperty::SourceNotIn(vec![value]))
            }
            (n, "=") if n == words::OP.0 => Ok(NodeProperty::Op(value)),
            (n, "!=") if n == words::OP.0 => Ok(NodeProperty::OpNotIn(vec![value])),
            (n, _)
                if inline_facts != InlineFactMode::Allowed
                    || n == words::MATCHES.0
                    || n == words::EXCLUDES.0
                    || n == words::CAPTURE.0
                    || n == words::SOURCE.0
                    || n == words::TEXT.0
                    || n == words::OP.0 =>
            {
                Err(cursor.position)
            }
            _ => Ok(NodeProperty::Fact {
                property: name,
                operator: op.to_owned().into(),
                value: InlineFactValue::Bytes(value),
            }),
        }
    }

    /// Read a correlated scope, including its reduction and optional wrapper path.
    fn read_edge(&self, cursor: &mut QueryCursor<'_>) -> Result<PatternEdge, ByteOffset> {
        let count = self.consume_keyword(cursor, words::COUNT);
        let mut seal = if count.is_ok() {
            read_mark(cursor, Punctuation('('))?;
            Quantifier::Exists
        } else if self.consume_keyword(cursor, words::NOT).is_ok() {
            self.consume_keyword(cursor, words::EXISTS)?;
            Quantifier::Absent
        } else if self.consume_keyword(cursor, words::FIRST).is_ok() {
            Quantifier::First
        } else if self.consume_keyword(cursor, words::LAST).is_ok() {
            Quantifier::Last
        } else {
            let _exists = self.consume_keyword(cursor, words::EXISTS);
            Quantifier::Exists
        };
        let axis = [
            (words::HAS, PatternAxis::Has),
            (words::CONTAINS, PatternAxis::Contains),
            (words::AFTER, PatternAxis::After),
            (words::PARENT, PatternAxis::Parent),
            (words::NEAREST, PatternAxis::Nearest),
            (words::ANCESTOR, PatternAxis::Ancestor),
            (words::BEFORE, PatternAxis::Before),
            (words::NEXT, PatternAxis::Next),
            (words::PREV, PatternAxis::Prev),
            (words::PRIOR, PatternAxis::Prior),
            (words::LEADING, PatternAxis::Leading),
        ]
        .into_iter()
        .find_map(|(kw, axis)| match self.consume_keyword(cursor, kw) {
            Ok(()) => Some(axis),
            Err(_) => None,
        });
        let axis = if let Some(axis) = axis {
            axis
        } else {
            let field = self.read_name(cursor)?;
            read_mark(cursor, Punctuation(':'))?;
            PatternAxis::Field(field)
        };
        let through = if self.consume_keyword(cursor, words::THROUGH).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let step = self.read_name(cursor)?;
            read_mark(cursor, Punctuation(')'))?;
            read_mark(cursor, Punctuation('*'))?;
            PatternPath::Through(step)
        } else if self.consume_keyword(cursor, words::OUTSIDE).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let mut stops = vec![self.read_name(cursor)?];
            while read_mark(cursor, Punctuation('|')).is_ok() {
                stops.push(self.read_name(cursor)?);
            }
            read_mark(cursor, Punctuation(')'))?;
            PatternPath::Outside(stops)
        } else {
            PatternPath::Direct
        };
        let target = self.read_tree(cursor)?;
        if count.is_ok() {
            read_mark(cursor, Punctuation(')'))?;
            seal = if read_mark(cursor, Punctuation('>')).is_ok() {
                Quantifier::MoreThan(self.read_number(cursor)?)
            } else {
                read_mark(cursor, Punctuation('='))?;
                Quantifier::Count(self.read_number(cursor)?)
            };
        }
        Ok(PatternEdge {
            axis,
            through,
            seal,
            target,
        })
    }

    /// Parse path selectors with the same quoted kind names as structural selectors.
    fn read_path(&self, cursor: &mut QueryCursor<'_>) -> Result<PathQuery, ByteOffset> {
        let mode = self.read_name(cursor)?;
        read_mark(cursor, Punctuation('('))?;
        let predicate = if mode.as_ref() == words::VOID.0 {
            PathQuery::Void
        } else if mode.as_ref() == words::BEFORE.0 {
            let mut targets = vec![self.read_name(cursor)?];
            while read_mark(cursor, Punctuation('|')).is_ok() {
                targets.push(self.read_name(cursor)?);
            }
            read_mark(cursor, Punctuation(','))?;
            let parent = self.read_name(cursor)?;
            read_mark(cursor, Punctuation('/'))?;
            let child = self.read_name(cursor)?;
            PathQuery::Before(targets, parent, child)
        } else {
            let test = if mode.as_ref() == words::MISSING.0 {
                OccurrenceTest::Missing
            } else if mode.as_ref() == words::REPEATED.0 {
                OccurrenceTest::Repeated
            } else if mode.as_ref() == words::PRESENT.0 {
                OccurrenceTest::Present
            } else if mode.as_ref() == words::ABSENT.0 {
                OccurrenceTest::Absent
            } else {
                return Err(cursor.position);
            };
            let mut selectors = Vec::new();
            loop {
                let mut kinds = Vec::new();
                let mut operators = BTreeMap::new();
                loop {
                    kinds.push(self.read_name(cursor)?);
                    if read_mark(cursor, Punctuation('[')).is_ok() {
                        let _previous =
                            operators.insert((kinds.len() - 1).into(), self.read_name(cursor)?);
                        read_mark(cursor, Punctuation(']'))?;
                    }
                    if read_mark(cursor, Punctuation('/')).is_err() {
                        break;
                    }
                }
                let selection = if read_mark(cursor, Punctuation('#')).is_ok() {
                    let position = usize::try_from(i64::from(self.read_number(cursor)?))
                        .map_err(|_error| cursor.position)?
                        .checked_sub(1)
                        .ok_or(cursor.position)?;
                    WitnessSelection::At(position.into())
                } else {
                    WitnessSelection::All
                };
                selectors.push(InstructionSelector {
                    kinds,
                    operators,
                    selection,
                });
                if read_mark(cursor, Punctuation(',')).is_err() {
                    break;
                }
            }
            PathQuery::Count(test, selectors)
        };
        read_mark(cursor, Punctuation(')'))?;
        Ok(predicate)
    }

    /// Parentheses, integer literals, source properties and scalar calls.
    fn read_atom(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenValue, ByteOffset> {
        if read_mark(cursor, Punctuation('(')).is_ok() {
            let value = self.read_value(cursor)?;
            read_mark(cursor, Punctuation(')'))?;
            return Ok(value);
        }
        let rest = <&str>::from(read_space(cursor));
        if rest.starts_with('"') {
            return self.read_name(cursor).map(WrittenValue::Bytes);
        }
        if rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return self.read_number(cursor).map(WrittenValue::Number);
        }
        let name = self.read_name(cursor)?;
        if read_mark(cursor, Punctuation('(')).is_ok() {
            let argument = |input: &mut QueryCursor<'_>| {
                if name.as_ref() == words::BETWEEN.0 {
                    self.read_name(input).map(|binding| {
                        WrittenValue::Property(binding, words::TEXT.0.to_owned().into())
                    })
                } else {
                    self.read_value(input)
                }
            };
            let mut args = vec![argument(cursor)?];
            while read_mark(cursor, Punctuation(',')).is_ok() {
                args.push(argument(cursor)?);
            }
            read_mark(cursor, Punctuation(')'))?;
            return Ok(WrittenValue::Call(name, args));
        }
        if read_mark(cursor, Punctuation('.')).is_ok() {
            return Ok(WrittenValue::Property(name, self.read_name(cursor)?));
        }
        Err(cursor.position)
    }

    /// Addition and subtraction associate left to right.
    fn read_value(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenValue, ByteOffset> {
        let mut value = self.read_atom(cursor)?;
        loop {
            if read_mark(cursor, Punctuation('+')).is_ok() {
                value = WrittenValue::Add(Box::new(value), Box::new(self.read_atom(cursor)?));
            } else if read_mark(cursor, Punctuation('-')).is_ok() {
                value = WrittenValue::Subtract(Box::new(value), Box::new(self.read_atom(cursor)?));
            } else {
                return Ok(value);
            }
        }
    }

    /// Read a match condition with all sibling captures in scope.
    fn read_comparison(
        &self,
        cursor: &mut QueryCursor<'_>,
    ) -> Result<WrittenComparison, ByteOffset> {
        let left = self.read_value(cursor)?;
        let mut probe = *cursor;
        if self.consume_keyword(&mut probe, words::NOT).is_ok()
            && self.consume_keyword(&mut probe, words::IN).is_ok()
        {
            *cursor = probe;
            return Ok(WrittenComparison {
                left,
                operator: [words::NOT.0, words::IN.0].join(words::SPACE).into(),
                right: WrittenValue::ByteSet(self.read_word_set(cursor)?),
            });
        }
        if self.consume_keyword(cursor, words::IN).is_ok() {
            return Ok(WrittenComparison {
                left,
                operator: words::IN.0.to_owned().into(),
                right: WrittenValue::ByteSet(self.read_word_set(cursor)?),
            });
        }
        for kw in [words::STARTS_WITH, words::ENDS_WITH] {
            let mut kw_probe = *cursor;
            let negated = self.consume_keyword(&mut kw_probe, words::NOT).is_ok();
            if self.consume_keyword(&mut kw_probe, kw).is_ok() {
                *cursor = kw_probe;
                return Ok(WrittenComparison {
                    left,
                    operator: if negated {
                        [words::NOT.0, kw.0].join(words::SPACE).into()
                    } else {
                        kw.0.to_owned().into()
                    },
                    right: self.read_value(cursor)?,
                });
            }
        }
        let rest = <&str>::from(read_space(cursor));
        let operator = words::COMPARISONS
            .iter()
            .find(|op| rest.starts_with(op.0))
            .ok_or(cursor.position)?;
        cursor.position = (usize::from(cursor.position) + operator.0.len()).into();
        let right = if matches!(&left,WrittenValue::Property(_,key) if key.as_ref()==words::FLOW_PATH.0)
        {
            WrittenValue::Path(self.read_path(cursor)?)
        } else {
            self.read_value(cursor)?
        };
        Ok(WrittenComparison {
            left,
            operator: operator.0.to_owned().into(),
            right,
        })
    }

    /// A policy can only decide whether to suppress the result.
    fn read_suppression(
        &self,
        cursor: &mut QueryCursor<'_>,
    ) -> Result<WrittenSuppression, ByteOffset> {
        let suppression = if self.consume_keyword(cursor, words::SUPPRESS).is_ok() {
            let name = self.read_name(cursor)?;
            read_mark(cursor, Punctuation('('))?;
            let argument = self.read_name(cursor)?;
            if name.as_ref() == words::COMMENTS {
                if read_mark(cursor, Punctuation(')')).is_ok() {
                    self.consume_keyword(cursor, words::FROM)?;
                    let module = self.read_name(cursor)?;
                    let source = self.library.0.get(&module).ok_or(cursor.position)?;
                    let mut body = QueryCursor {
                        original: source.as_ref().into(),
                        position: 0_usize.into(),
                    };
                    self.consume_keyword(&mut body, Terminal(words::COMMENTS))?;
                    read_mark(&mut body, Punctuation('('))?;
                    let policy = self.read_comment_grammar(&mut body, argument)?;
                    read_mark(&mut body, Punctuation(';'))?;
                    if !<&str>::from(read_space(&mut body)).is_empty() {
                        return Err(cursor.position);
                    }
                    return Ok(policy);
                }
                read_mark(cursor, Punctuation(','))?;
                return self.read_comment_grammar(cursor, argument);
            }
            let owner = if read_mark(cursor, Punctuation(',')).is_ok() {
                CaptureName::Named(self.read_name(cursor)?)
            } else {
                CaptureName::Anonymous
            };
            read_mark(cursor, Punctuation(')'))?;
            WrittenSuppression::Call(SuppressionCall {
                name,
                argument,
                owner,
            })
        } else {
            WrittenSuppression::Unconditional
        };
        Ok(suppression)
    }

    /// Inline and imported policies share the same capture grammar.
    fn read_comment_grammar(
        &self,
        cursor: &mut QueryCursor<'_>,
        argument: WordText,
    ) -> Result<WrittenSuppression, ByteOffset> {
        let directive = self.read_name(cursor)?;
        read_mark(cursor, Punctuation(','))?;
        let entry = self.read_name(cursor)?;
        read_mark(cursor, Punctuation(')'))?;
        Ok(WrittenSuppression::Comments {
            rule: argument,
            directive,
            entry,
        })
    }

    /// Read the terminal projection into the rule.
    fn read_projection(
        &self,
        cursor: &mut QueryCursor<'_>,
        emit: &mut WordText,
    ) -> Result<WrittenExtent, ByteOffset> {
        let extent = if read_mark(cursor, Punctuation('(')).is_ok() {
            let mode = std::mem::replace(emit, self.read_name(cursor)?);
            if mode.as_ref() == words::FIRST.0 {
                read_mark(cursor, Punctuation(')'))?;
                return Ok(WrittenExtent::First);
            }
            read_mark(cursor, Punctuation(','))?;
            let end = self.read_name(cursor)?;
            read_mark(cursor, Punctuation(')'))?;
            match mode.as_ref() {
                name if name == words::SPAN.0 => WrittenExtent::Span(end),
                name if name == words::FROM_LINE.0 => WrittenExtent::FromLine(end),
                name if name == words::THROUGH_LINE.0 => WrittenExtent::ThroughLine(end),
                name if name == words::UNTIL.0 => WrittenExtent::Until(end),
                name if name == words::SINCE.0 => WrittenExtent::Since(end),
                name if name == words::LINE_UNTIL.0 => WrittenExtent::LineUntil(end),
                name if name == words::GAP.0 => WrittenExtent::Gap(end),
                name if name == words::KEYED.0 => WrittenExtent::Keyed(end),
                _ => return Err(cursor.position),
            }
        } else {
            WrittenExtent::Single
        };
        if read_mark(cursor, Punctuation('.')).is_ok() {
            self.consume_keyword(cursor, words::SPAN)?;
        }
        Ok(extent)
    }

    /// Read definitions and exactly one terminal projection.
    fn read_rule<'a>(&'a self, cursor: &mut QueryCursor<'a>) -> Result<MatchRule, PatternError> {
        let mut patterns = Vec::new();
        let mut steps = Vec::new();
        loop {
            let import = self.consume_keyword(cursor, words::IMPORT);
            let class = if self.consume_keyword(cursor, words::PATTERN).is_ok() {
                words::PATTERN
            } else if self.consume_keyword(cursor, words::STEP).is_ok() {
                words::STEP
            } else if import.is_ok() {
                return Err(cursor.position.into());
            } else {
                break;
            };
            let declared = self.read_name(cursor)?;
            let mut declaration = |body: &mut QueryCursor<'_>, name| -> Result<(), ByteOffset> {
                read_mark(body, Punctuation('='))?;
                if class.0 == words::PATTERN.0 {
                    patterns.push(PatternDefinition {
                        name,
                        body: self.read_tree(body)?,
                    });
                } else {
                    let kind = self.read_name(body)?;
                    read_mark(body, Punctuation('.'))?;
                    steps.push(StepDefinition {
                        name,
                        body: WrapperStep {
                            kind,
                            field: self.read_name(body)?,
                        },
                    });
                }
                Ok(())
            };
            if import.is_ok() {
                self.consume_keyword(cursor, words::FROM)?;
                let module = self.read_name(cursor)?;
                let source = self.library.0.get(&module).ok_or(cursor.position)?;
                let mut external = QueryCursor {
                    original: source.as_ref().into(),
                    position: 0_usize.into(),
                };
                let read_import = || -> Result<(), ByteOffset> {
                    self.consume_keyword(&mut external, class)?;
                    let _space = read_space(&mut external);
                    let start = external.position;
                    if self.read_name(&mut external)? != declared {
                        return Err(start);
                    }
                    declaration(&mut external, declared)?;
                    read_mark(&mut external, Punctuation(';'))?;
                    if !<&str>::from(read_space(&mut external)).is_empty() {
                        return Err(external.position);
                    }
                    Ok(())
                };
                read_import().map_err(|offset| PatternError::Module(module, offset))?;
            } else {
                declaration(cursor, declared)?;
            }
            read_mark(cursor, Punctuation(';'))?;
        }
        let first = self.read_clause(cursor)?;
        let mut alternatives = Vec::new();
        while !<&str>::from(read_space(cursor)).is_empty() {
            alternatives.push(self.read_clause(cursor)?);
        }
        Ok(MatchRule {
            patterns,
            steps,
            first,
            alternatives,
        })
    }

    /// Every match has its own bindings, predicates and projection.
    fn read_clause(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenClause, PatternError> {
        self.consume_keyword(cursor, words::MATCH)?;
        let mut conditions = Vec::new();
        let mut or_groups = Vec::new();
        let root = self.read_shape(
            cursor,
            &mut conditions,
            &mut or_groups,
            InlineFactMode::ClauseOnly,
        )?;
        read_mark(cursor, Punctuation(';'))?;
        let exclude = self.consume_keyword(cursor, words::EXCLUDE).is_ok();
        if !exclude {
            self.consume_keyword(cursor, words::EMIT)?;
        }
        let mut emit = self.read_name(cursor)?;
        let projection = self.read_projection(cursor, &mut emit)?;
        let extent = match (exclude, projection) {
            (true, WrittenExtent::Single) => WrittenExtent::Exclude(CaptureName::Anonymous),
            (true, WrittenExtent::Keyed(key)) => WrittenExtent::Exclude(CaptureName::Named(key)),
            (true, WrittenExtent::Span(end)) => WrittenExtent::ExcludeSpan(end),
            (true, _) => return Err(cursor.position.into()),
            (false, extent) => extent,
        };
        let suppression = self.read_suppression(cursor)?;
        read_mark(cursor, Punctuation(';'))?;
        Ok(WrittenClause {
            root,
            emit,
            extent,
            conditions,
            or_groups,
            suppression,
        })
    }
}

impl From<ByteOffset> for PatternError {
    fn from(offset: ByteOffset) -> Self {
        Self::Rule(offset)
    }
}
