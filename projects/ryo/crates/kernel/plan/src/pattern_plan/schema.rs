//! Compile-time value domains and pure schema conversions for structural planning.
use super::constants as words;
use super::types::{
    CaptureMode, Comparison, EdgeKey, EmissionPolicy, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, PatternFault, PolicyRequest, PolicyScope, Seal, StructuralMatch,
};
use ryo_relations::description::types::{KindVocabulary, SuppressionKind, SyntaxProperty};
use ryo_ryoql::pattern::types::{
    MatchRule, PathQuery, PatternEdge, PatternEdgeKey, PatternHead, WrittenClause, WrittenPattern,
    WrittenSuppression,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::collections::HashSet;
use std::ops::ControlFlow;

/// Maximum expanded clauses allowed from `@a | @b` pattern alternations in one written clause.
const MAX_ALTERNATION_EXPANSION: usize = 16;

/// Clauses produced by expanding `@a | @b` pattern alternations in one written clause.
pub(super) struct ExpandedClauses(pub(super) Vec<WrittenClause>);

impl TryFrom<(&WrittenClause, &MatchRule)> for ExpandedClauses {
    type Error = PatternFault;
    fn try_from((clause, rule): (&WrittenClause, &MatchRule)) -> Result<Self, Self::Error> {
        let mut visited = HashSet::new();
        let ExpandedPatterns(roots) =
            ExpandedPatterns::try_from((&clause.root, rule, &mut visited))?;
        Ok(Self(
            roots
                .into_iter()
                .map(|root| WrittenClause {
                    root,
                    emit: clause.emit.clone(),
                    extent: clause.extent.clone(),
                    conditions: clause.conditions.clone(),
                    or_groups: clause.or_groups.clone(),
                    suppression: clause.suppression.clone(),
                })
                .collect(),
        ))
    }
}

/// Patterns produced by expanding `@a | @b` alternations with a strict expansion cap.
struct ExpandedPatterns(Vec<WrittenPattern>);

impl TryFrom<(&WrittenPattern, &MatchRule, &mut HashSet<WordText>)> for ExpandedPatterns {
    type Error = PatternFault;
    fn try_from(
        (pattern, rule, visited): (&WrittenPattern, &MatchRule, &mut HashSet<WordText>),
    ) -> Result<Self, Self::Error> {
        let heads: Vec<PatternHead> = match &pattern.head {
            PatternHead::References(refs) => {
                if refs.is_empty() || refs.len() > MAX_ALTERNATION_EXPANSION {
                    return Err(PatternFault::Element);
                }
                refs.iter().cloned().map(PatternHead::Reference).collect()
            }
            PatternHead::Reference(name) => {
                if visited.insert(name.clone()) {
                    let mut out = vec![PatternHead::Reference(name.clone())];
                    if let Some(def) = rule.patterns.iter().find(|item| item.name == *name)
                        && let PatternHead::References(refs) = &def.body.head
                    {
                        if refs.is_empty() || refs.len() > MAX_ALTERNATION_EXPANSION {
                            return Err(PatternFault::Element);
                        }
                        out = refs.iter().cloned().map(PatternHead::Reference).collect();
                    }
                    let _removed = visited.remove(name);
                    out
                } else {
                    vec![PatternHead::Reference(name.clone())]
                }
            }
            other @ (PatternHead::Kinds(_) | PatternHead::Except(_)) => vec![other.clone()],
        };
        let mut edge_lists: Vec<Vec<PatternEdge>> = vec![Vec::with_capacity(pattern.edges.len())];
        for edge in &pattern.edges {
            let Self(targets) = Self::try_from((&edge.target, rule, &mut *visited))?;
            let next_len = edge_lists
                .len()
                .checked_mul(targets.len())
                .ok_or(PatternFault::Element)?;
            if next_len > MAX_ALTERNATION_EXPANSION {
                return Err(PatternFault::Element);
            }
            let mut next = Vec::with_capacity(next_len);
            for prefix in &edge_lists {
                for target in &targets {
                    let mut combined = prefix.clone();
                    combined.push(PatternEdge {
                        axis: edge.axis.clone(),
                        through: edge.through.clone(),
                        seal: edge.seal,
                        key: edge.key.clone(),
                        target: target.clone(),
                    });
                    next.push(combined);
                }
            }
            edge_lists = next;
        }
        let total = heads
            .len()
            .checked_mul(edge_lists.len())
            .ok_or(PatternFault::Element)?;
        if total > MAX_ALTERNATION_EXPANSION {
            return Err(PatternFault::Element);
        }
        let mut out = Vec::with_capacity(total);
        for head in &heads {
            for edges in &edge_lists {
                out.push(WrittenPattern {
                    bind: pattern.bind.clone(),
                    head: head.clone(),
                    class: pattern.class,
                    properties: pattern.properties.clone(),
                    edges: edges.clone(),
                });
            }
        }
        Ok(Self(out))
    }
}

/// Capture names referenced inside `on a.prop = b.prop` sibling edge keys.
pub(super) struct EdgeKeyCaptures(pub(super) Vec<WordText>);

impl From<(&WrittenPattern, &MatchRule)> for EdgeKeyCaptures {
    fn from((pattern, rule): (&WrittenPattern, &MatchRule)) -> Self {
        let mut out = Vec::new();
        let mut visited = HashSet::new();
        let mut stack = vec![pattern];
        while let Some(current) = stack.pop() {
            match &current.head {
                PatternHead::Reference(name) => {
                    if visited.insert(name.clone())
                        && let Some(def) = rule.patterns.iter().find(|item| item.name == *name)
                    {
                        stack.push(&def.body);
                    }
                }
                PatternHead::References(refs) => {
                    for name in refs {
                        if visited.insert(name.clone())
                            && let Some(def) = rule.patterns.iter().find(|item| item.name == *name)
                        {
                            stack.push(&def.body);
                        }
                    }
                }
                PatternHead::Kinds(_) | PatternHead::Except(_) => {}
            }
            for edge in &current.edges {
                if let PatternEdgeKey::Equal { left, right, .. } = &edge.key {
                    out.push(left.clone());
                    out.push(right.clone());
                }
                stack.push(&edge.target);
            }
        }
        Self(out)
    }
}

/// Whether a vocabulary node kind is a pure lexical leaf (zero AST node descendants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafKind {
    /// No AST node descendants in the declared grammar closure.
    Leaf,
    /// Compound production or undeclared kind.
    Compound,
}

impl From<(&KindVocabulary, Count, KindBits)> for LeafKind {
    fn from((vocabulary, node_count, kind): (&KindVocabulary, Count, KindBits)) -> Self {
        let code = u16::from(kind);
        if usize::from(code) < usize::from(node_count)
            && vocabulary.grammar.iter().any(|entry| {
                entry.root == code
                    && entry
                        .descendants
                        .iter()
                        .all(|&desc| usize::from(desc) >= usize::from(node_count))
            })
        {
            Self::Leaf
        } else {
            Self::Compound
        }
    }
}

/// Non-empty operator spellings validated against `vocabulary.fixed`.
pub(super) struct CheckedOpSpellings(pub(super) Vec<WordText>);

impl TryFrom<(&KindVocabulary, &[WordText])> for CheckedOpSpellings {
    type Error = PatternFault;
    fn try_from((vocabulary, names): (&KindVocabulary, &[WordText])) -> Result<Self, Self::Error> {
        if names.is_empty() {
            return Err(PatternFault::Element);
        }
        for name in names {
            if !vocabulary
                .fixed
                .iter()
                .any(|entry| entry.as_ref() == name.as_ref())
            {
                return Err(PatternFault::Element);
            }
        }
        Ok(Self(names.to_vec()))
    }
}

/// Whether a shape or its non-`Absent` descendants bind a given capture slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotPresence {
    /// Slot is bound inside the shape.
    Bound,
    /// Slot is not bound inside the shape.
    Absent,
}

impl From<(&StructuralMatch, Count)> for SlotPresence {
    fn from((shape, wanted): (&StructuralMatch, Count)) -> Self {
        let here = match shape.capture {
            CaptureMode::Project => wanted == Count(0),
            CaptureMode::Operand(index) => wanted == index,
            CaptureMode::Local => false,
        };
        if here
            || shape.edges.iter().any(|edge| {
                edge.seal != Seal::Absent && Self::from((&edge.target, wanted)) == Self::Bound
            })
        {
            Self::Bound
        } else {
            Self::Absent
        }
    }
}

/// Whether a property can index an `after`/`before ... on` sibling lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyIndexability {
    /// Eligible for O(N) hash-indexed sibling lookups.
    Indexable,
    /// Not indexable as a sibling key.
    Unsupported,
}

impl From<MatchProperty> for KeyIndexability {
    fn from(property: MatchProperty) -> Self {
        match property {
            MatchProperty::Text
            | MatchProperty::Start
            | MatchProperty::End
            | MatchProperty::FieldIndex
            | MatchProperty::Fact(
                SyntaxProperty::ExpressionKey
                | SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::BindingId
                | SyntaxProperty::ScopeId
                | SyntaxProperty::StringDecoded
                | SyntaxProperty::NumericOrder
                | SyntaxProperty::NumericValue
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::DecorationItem,
            ) => Self::Indexable,
            MatchProperty::File
            | MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column
            | MatchProperty::Fact(_) => Self::Unsupported,
        }
    }
}

/// Count descendant and unkeyed sibling scans bottom up after all definitions have been expanded.
pub(super) struct DescendantScans {
    /// Total descendant scans inside this subtree.
    descendants: Count,
    /// Total unkeyed `After` / `Before` scans inside this subtree.
    unkeyed_siblings: Count,
}

impl TryFrom<(&StructuralMatch, &KindVocabulary)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (shape, vocabulary): (&StructuralMatch, &KindVocabulary),
    ) -> Result<Self, Self::Error> {
        let mut descendants = 0_usize;
        let mut unkeyed_siblings = 0_usize;
        for edge in &shape.edges {
            let child = Self::try_from((&edge.target, vocabulary))?;
            let nested = usize::from(child.descendants);
            let nested_sibs = usize::from(child.unkeyed_siblings);
            if edge.navigation == Navigation::Ancestor && nested > 0 {
                if nested > 1 {
                    return Err(PatternFault::Element);
                }
                for kind in &edge.target.kinds {
                    let word = vocabulary
                        .kinds
                        .get(usize::from(u16::from(*kind)))
                        .ok_or(PatternFault::Element)?;
                    if vocabulary.roots.contains(word) {
                        return Err(PatternFault::Element);
                    }
                }
            }
            let is_unkeyed_range_sib =
                matches!(edge.navigation, Navigation::After | Navigation::Before)
                    && edge.key == EdgeKey::Unkeyed;
            // Compile-time perf rail: forbid O(N^3) nested unkeyed sibling scans and O(N^2 * M) unkeyed sibling x descendant scans.
            if is_unkeyed_range_sib && (nested_sibs > 0 || nested > 0) {
                return Err(PatternFault::Element);
            }
            descendants += nested + usize::from(edge.navigation == Navigation::Descendant);
            unkeyed_siblings += nested_sibs + usize::from(is_unkeyed_range_sib);
        }
        Ok(Self {
            descendants: descendants.into(),
            unkeyed_siblings: unkeyed_siblings.into(),
        })
    }
}

/// Scalar domains are checked before visiting any file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
}

impl From<&MatchValue> for ScalarDomain {
    fn from(value: &MatchValue) -> Self {
        match value {
            MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::ExpressionKey)) => {
                ScalarDomain::Expression
            }
            MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Read(
                _,
                MatchProperty::Text
                | MatchProperty::File
                | MatchProperty::Fact(
                    SyntaxProperty::NumericOrder
                    | SyntaxProperty::NumericDigits
                    | SyntaxProperty::NumericSuffix
                    | SyntaxProperty::StringDecoded
                    | SyntaxProperty::StaticName
                    | SyntaxProperty::QualifiedName
                    | SyntaxProperty::DecorationTarget
                    | SyntaxProperty::DecorationItem
                    | SyntaxProperty::BindingKind
                    | SyntaxProperty::BindingState
                    | SyntaxProperty::BindingAccess
                    | SyntaxProperty::PatternStatus
                    | SyntaxProperty::PatternFlags
                    | SyntaxProperty::PatternCharacter
                    | SyntaxProperty::BindingTarget
                    | SyntaxProperty::PatternReference
                    | SyntaxProperty::PatternIssue
                    | SyntaxProperty::PatternSequence
                    | SyntaxProperty::BindingDeclaration
                    | SyntaxProperty::PatternClass
                    | SyntaxProperty::DecorationArguments,
                ),
            )
            | MatchValue::Between(_, _)
            | MatchValue::StripSuffix(_, _)
            | MatchValue::StripPrefix(_, _) => ScalarDomain::Text,
            MatchValue::BitLength(..)
            | MatchValue::SameSet(..)
            | MatchValue::Path(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::Number(_)
            | MatchValue::Read(_, _)
            | MatchValue::Add(_, _)
            | MatchValue::Subtract(_, _) => ScalarDomain::Number,
        }
    }
}

/// Closed grammar or catalog column resolved from a surface property word.
pub(super) struct BoundProperty(pub(super) MatchProperty);

impl TryFrom<&WordText> for BoundProperty {
    type Error = PatternFault;
    fn try_from(word: &WordText) -> Result<Self, Self::Error> {
        Ok(Self(match word.as_ref() {
            words::TEXT | words::SOURCE => MatchProperty::Text,
            words::LINE | words::START_LINE => MatchProperty::Line,
            words::END_LINE => MatchProperty::EndLine,
            words::START => MatchProperty::Start,
            words::END => MatchProperty::End,
            words::COLUMN => MatchProperty::Column,
            words::FIELD_INDEX => MatchProperty::FieldIndex,
            words::EXPRESSION_KEY => MatchProperty::Fact(SyntaxProperty::ExpressionKey),
            words::EXPRESSION_PURE => MatchProperty::Fact(SyntaxProperty::ExpressionPure),
            words::NUMERIC_RADIX => MatchProperty::Fact(SyntaxProperty::NumericRadix),
            words::NUMERIC_VALUE => MatchProperty::Fact(SyntaxProperty::NumericValue),
            words::NUMERIC_DIGITS => MatchProperty::Fact(SyntaxProperty::NumericDigits),
            words::NUMERIC_SUFFIX => MatchProperty::Fact(SyntaxProperty::NumericSuffix),
            words::NUMERIC_FLOAT => MatchProperty::Fact(SyntaxProperty::NumericFloat),
            words::NUMERIC_INTEGER_GROUP => {
                MatchProperty::Fact(SyntaxProperty::NumericIntegerGroup)
            }
            words::NUMERIC_FRACTION_GROUP => {
                MatchProperty::Fact(SyntaxProperty::NumericFractionGroup)
            }
            words::NUMERIC_INTEGER_LENGTH => {
                MatchProperty::Fact(SyntaxProperty::NumericIntegerLength)
            }
            words::NUMERIC_FRACTION_LENGTH => {
                MatchProperty::Fact(SyntaxProperty::NumericFractionLength)
            }
            words::RANGE_END => MatchProperty::Fact(SyntaxProperty::RangeEnd),
            words::NUMERIC_ORDER => MatchProperty::Fact(SyntaxProperty::NumericOrder),
            words::RANGE_START => MatchProperty::Fact(SyntaxProperty::RangeStart),
            words::NUMERIC_WIDTH => MatchProperty::Fact(SyntaxProperty::NumericWidth),
            words::STATIC_NAME => MatchProperty::Fact(SyntaxProperty::StaticName),
            words::QUALIFIED_NAME => MatchProperty::Fact(SyntaxProperty::QualifiedName),
            words::NUMERIC_EXACT => MatchProperty::Fact(SyntaxProperty::NumericExact),
            words::STRING_DECODED => MatchProperty::Fact(SyntaxProperty::StringDecoded),
            words::STRING_RAW => MatchProperty::Fact(SyntaxProperty::StringRaw),
            words::STRING_ESCAPED => MatchProperty::Fact(SyntaxProperty::StringEscaped),
            words::FILE => MatchProperty::File,
            words::BINDING_ID => MatchProperty::Fact(SyntaxProperty::BindingId),
            words::BINDING_KIND => MatchProperty::Fact(SyntaxProperty::BindingKind),
            words::BINDING_STATE => MatchProperty::Fact(SyntaxProperty::BindingState),
            words::BINDING_ACCESS => MatchProperty::Fact(SyntaxProperty::BindingAccess),
            words::BINDING_READS => MatchProperty::Fact(SyntaxProperty::BindingReads),
            words::BINDING_WRITES => MatchProperty::Fact(SyntaxProperty::BindingWrites),
            words::SCOPE_ID => MatchProperty::Fact(SyntaxProperty::ScopeId),
            words::FLOW_REACHABLE => MatchProperty::Fact(SyntaxProperty::FlowReachable),
            words::FLOW_IMPLICIT_RETURN => MatchProperty::Fact(SyntaxProperty::FlowImplicitReturn),
            words::PATTERN_STATUS => MatchProperty::Fact(SyntaxProperty::PatternStatus),
            words::PATTERN_FLAGS => MatchProperty::Fact(SyntaxProperty::PatternFlags),
            words::PATTERN_CHARACTER => MatchProperty::Fact(SyntaxProperty::PatternCharacter),
            words::PATTERN_CLASS => MatchProperty::Fact(SyntaxProperty::PatternClass),
            words::BINDING_DEPTH => MatchProperty::Fact(SyntaxProperty::BindingDepth),
            words::BINDING_VALUE_READS => MatchProperty::Fact(SyntaxProperty::BindingValueReads),
            words::BINDING_DECLARATION => MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
            words::PATTERN_SEQUENCE => MatchProperty::Fact(SyntaxProperty::PatternSequence),
            words::PATTERN_ISSUE => MatchProperty::Fact(SyntaxProperty::PatternIssue),
            words::PATTERN_REFERENCE => MatchProperty::Fact(SyntaxProperty::PatternReference),
            words::BINDING_TARGET => MatchProperty::Fact(SyntaxProperty::BindingTarget),
            words::DECORATION_ITEM => MatchProperty::Fact(SyntaxProperty::DecorationItem),
            words::DECORATION_TARGET => MatchProperty::Fact(SyntaxProperty::DecorationTarget),
            words::DECORATION_ARGUMENTS => MatchProperty::Fact(SyntaxProperty::DecorationArguments),
            _ => return Err(PatternFault::Element),
        }))
    }
}

/// Element class of a captured slot inside a lowered `StructuralMatch`.
struct BindingElement(ControlFlow<MatchElement>);

impl From<(&StructuralMatch, Count)> for BindingElement {
    fn from((shape, slot): (&StructuralMatch, Count)) -> Self {
        let mode = if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        };
        if shape.capture == mode {
            Self(ControlFlow::Break(shape.element))
        } else {
            Self(
                shape
                    .edges
                    .iter()
                    .try_for_each(|edge| Self::from((&edge.target, slot)).0),
            )
        }
    }
}

/// Proof that a regex comparison only targets lexical tokens or bounded string facts.
pub(super) struct CheckedRegexGuard;

impl TryFrom<(&StructuralMatch, &MatchCondition)> for CheckedRegexGuard {
    type Error = PatternFault;
    fn try_from((root, guard): (&StructuralMatch, &MatchCondition)) -> Result<Self, Self::Error> {
        if !matches!(guard.comparison, Comparison::Matches | Comparison::Excludes) {
            return Ok(Self);
        }
        let allowed_fact = matches!(
            &guard.left,
            MatchValue::Between(_, _)
                | MatchValue::Read(
                    _,
                    MatchProperty::File
                        | MatchProperty::Fact(
                            SyntaxProperty::StringDecoded
                                | SyntaxProperty::StaticName
                                | SyntaxProperty::QualifiedName
                                | SyntaxProperty::BindingTarget
                                | SyntaxProperty::PatternFlags
                                | SyntaxProperty::PatternCharacter
                                | SyntaxProperty::DecorationItem
                                | SyntaxProperty::DecorationTarget
                                | SyntaxProperty::NumericDigits
                                | SyntaxProperty::NumericSuffix,
                        ),
                )
        );
        let allowed_token = matches!(
            &guard.left,
            MatchValue::Read(slot, MatchProperty::Text)
                if BindingElement::from((root, *slot)).0 == ControlFlow::Break(MatchElement::Token)
        );
        if allowed_fact || allowed_token {
            Ok(Self)
        } else {
            Err(PatternFault::Element)
        }
    }
}

/// Proof that every kind and operator in a flow `PathQuery` exists in `vocabulary`.
pub(super) struct CheckedPathQuery;

impl TryFrom<(&PathQuery, &KindVocabulary, Count)> for CheckedPathQuery {
    type Error = PatternFault;
    fn try_from(
        (query, vocabulary, node_count): (&PathQuery, &KindVocabulary, Count),
    ) -> Result<Self, Self::Error> {
        let node = |name: &WordText| {
            let index = vocabulary
                .kinds
                .iter()
                .position(|word| word.as_ref() == name.as_ref())
                .ok_or_else(|| PatternFault::Kind(name.clone()))?;
            if index >= usize::from(node_count) {
                return Err(PatternFault::Element);
            }
            Ok(())
        };
        let operator = |name: &WordText| {
            if vocabulary
                .fixed
                .iter()
                .any(|word| word.as_ref() == name.as_ref())
            {
                Ok(())
            } else {
                Err(PatternFault::Element)
            }
        };
        match query {
            PathQuery::Void => {}
            PathQuery::Before(targets, parent, child) => {
                targets.iter().chain([parent, child]).try_for_each(node)?;
            }
            PathQuery::Count(_, selectors) => {
                for path in selectors {
                    path.kinds.iter().try_for_each(node)?;
                    path.operators.values().try_for_each(operator)?;
                }
            }
        }
        Ok(Self)
    }
}

/// Emission policy lowered from surface suppression syntax.
pub(super) struct BoundSuppression(pub(super) EmissionPolicy);

impl TryFrom<(&WrittenSuppression, PolicyScope)> for BoundSuppression {
    type Error = PatternFault;
    fn try_from(
        (suppression, owner): (&WrittenSuppression, PolicyScope),
    ) -> Result<Self, Self::Error> {
        Ok(Self(match suppression {
            WrittenSuppression::Unconditional => EmissionPolicy::Unconditional,
            WrittenSuppression::Comments {
                rule,
                directive,
                entry,
            } => EmissionPolicy::Comments {
                rule: rule.clone(),
                directive: directive.clone(),
                entry: entry.clone(),
            },
            WrittenSuppression::Call(call) => EmissionPolicy::Suppress(PolicyRequest {
                kind: match call.name.as_ref() {
                    words::ATTRIBUTES => SuppressionKind::Attributes,
                    _ => return Err(PatternFault::Suppression(call.name.clone())),
                },
                argument: call.argument.clone(),
                owner,
            }),
        }))
    }
}
