//! Pure `TryFrom` lowering of binding-local `NodeProperty` predicates into `StructuralTest`s.
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::{
    BoundProperty, CheckedOpSpellings, FactRegexEligibility, ScalarDomain,
};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, PatternFault,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{KindVocabulary, SyntaxProperty};
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, InlineFactValue, NodeProperty, TupleWordSet, WordSet,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::collections::BTreeMap;

/// Resolved non-empty string set lowered from either an inline list or a `const` alias.
pub(in crate::pattern_plan) struct ResolvedWordSet(pub(in crate::pattern_plan) Vec<WordText>);

impl TryFrom<(&[ConstDefinition], &WordSet)> for ResolvedWordSet {
    type Error = PatternFault;

    fn try_from((consts, set): (&[ConstDefinition], &WordSet)) -> Result<Self, Self::Error> {
        let values = match set {
            WordSet::Literal(items) => items,
            WordSet::Const(name) => {
                let def = consts
                    .iter()
                    .find(|def| def.name == *name)
                    .ok_or_else(|| PatternFault::Definition(name.clone()))?;
                let ConstValue::Words(items) = &def.value else {
                    return Err(PatternFault::Element);
                };
                items
            }
            WordSet::Param(name) => return Err(PatternFault::Definition(name.clone())),
        };
        if values.is_empty() {
            return Err(PatternFault::Element);
        }
        Ok(Self(values.clone()))
    }
}

/// Resolved non-empty fixed-arity tuple table lowered from an inline list or `const` alias.
pub(in crate::pattern_plan) struct ResolvedTupleSet(pub(in crate::pattern_plan) Vec<Vec<WordText>>);

impl TryFrom<(&[ConstDefinition], &TupleWordSet)> for ResolvedTupleSet {
    type Error = PatternFault;

    fn try_from((consts, set): (&[ConstDefinition], &TupleWordSet)) -> Result<Self, Self::Error> {
        let rows = match set {
            TupleWordSet::Literal(items) => items,
            TupleWordSet::Const(name) => {
                let def = consts
                    .iter()
                    .find(|def| def.name == *name)
                    .ok_or_else(|| PatternFault::Definition(name.clone()))?;
                let ConstValue::Tuples(items) = &def.value else {
                    return Err(PatternFault::Element);
                };
                items
            }
        };
        let Some(first) = rows.first() else {
            return Err(PatternFault::Element);
        };
        let arity = first.len();
        if arity < 2 || rows.iter().any(|row| row.len() != arity) {
            return Err(PatternFault::Element);
        }
        Ok(Self(rows.clone()))
    }
}

/// Shared compile-time context for lowering binding-local properties.
pub(in crate::pattern_plan) struct PropertyEnv<'a> {
    /// Vocabulary supplying kind and operator spellings.
    pub(in crate::pattern_plan) vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub(in crate::pattern_plan) node_count: Count,
    /// Declared `const` string-set aliases in this rule.
    pub(in crate::pattern_plan) consts: &'a [ConstDefinition],
    /// Allocated dense capture slots for resolving outer join targets.
    pub(in crate::pattern_plan) names: &'a [WordText],
    /// Self-match alias map (`alias -> canonical`).
    pub(in crate::pattern_plan) aliases: &'a BTreeMap<WordText, WordText>,
    /// Currently visible enclosing and earlier positive sibling capture names.
    pub(in crate::pattern_plan) visible: &'a FxHashSet<WordText>,
}

/// Whether a `MatchProperty` is supported by inline correlated join evaluation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JoinPropertySupport {
    /// Supported directly by `CompiledJoinTest`.
    Supported,
    /// File-level or collection/path property unsupported in join tests.
    Unsupported,
}

impl From<MatchProperty> for JoinPropertySupport {
    fn from(property: MatchProperty) -> Self {
        match property {
            MatchProperty::Fact(
                SyntaxProperty::FlowPath
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternClass
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternSequence
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::BindingDeclaration
                | SyntaxProperty::BindingTarget,
            )
            | MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable => Self::Unsupported,
            MatchProperty::Text
            | MatchProperty::Op
            | MatchProperty::Start
            | MatchProperty::End
            | MatchProperty::FieldIndex
            | MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column
            | MatchProperty::Fact(_) => Self::Supported,
        }
    }
}

/// Lowered inline correlated join predicate (`NodeProperty::Join`).
struct LoweredJoinTest(StructuralTest);

impl TryFrom<(&PropertyEnv<'_>, &WordText, &WordText, &WordText, &WordText)> for LoweredJoinTest {
    type Error = PatternFault;

    fn try_from(
        (env, self_prop_word, operator, other, other_prop_word): (
            &PropertyEnv<'_>,
            &WordText,
            &WordText,
            &WordText,
            &WordText,
        ),
    ) -> Result<Self, Self::Error> {
        let canonical = env.aliases.get(other).unwrap_or(other);
        if !env.visible.contains(canonical) && !env.visible.contains(other) {
            return Err(PatternFault::Binding(other.clone()));
        }
        let other_slot = env
            .names
            .iter()
            .position(|name| name == canonical)
            .ok_or_else(|| PatternFault::Binding(other.clone()))?;
        let BoundProperty(self_prop) = BoundProperty::try_from(self_prop_word)?;
        let BoundProperty(other_prop) = BoundProperty::try_from(other_prop_word)?;
        if JoinPropertySupport::from(self_prop) != JoinPropertySupport::Supported
            || JoinPropertySupport::from(other_prop) != JoinPropertySupport::Supported
        {
            return Err(PatternFault::Element);
        }
        let lhs_domain = ScalarDomain::from(&MatchValue::Read(0_usize.into(), self_prop));
        let rhs_domain = ScalarDomain::from(&MatchValue::Read(0_usize.into(), other_prop));
        if lhs_domain != rhs_domain {
            return Err(PatternFault::Element);
        }
        let comparison = match operator.as_ref() {
            words::EQUAL => Comparison::Equal,
            words::UNEQUAL => Comparison::Unequal,
            words::LESS => Comparison::Less,
            words::AT_MOST => Comparison::AtMost,
            words::GREATER => Comparison::Greater,
            words::AT_LEAST => Comparison::AtLeast,
            _ => return Err(PatternFault::Element),
        };
        if lhs_domain == ScalarDomain::Expression
            && !matches!(comparison, Comparison::Equal | Comparison::Unequal)
        {
            return Err(PatternFault::Element);
        }
        Ok(Self(StructuralTest::Join {
            other_slot: other_slot.into(),
            other_prop,
            self_prop,
            comparison,
        }))
    }
}

/// Lowered inline syntax-property predicate (`NodeProperty::Fact`).
struct LoweredFactTest(StructuralTest);

impl TryFrom<(&PropertyEnv<'_>, &WordText, &WordText, &InlineFactValue)> for LoweredFactTest {
    type Error = PatternFault;

    fn try_from(
        (env, property, operator, value): (
            &PropertyEnv<'_>,
            &WordText,
            &WordText,
            &InlineFactValue,
        ),
    ) -> Result<Self, Self::Error> {
        let BoundProperty(MatchProperty::Fact(prop)) = BoundProperty::try_from(property)? else {
            return Err(PatternFault::Element);
        };
        if matches!(
            prop,
            SyntaxProperty::FlowPath
                | SyntaxProperty::ExpressionKey
                | SyntaxProperty::NumericOrder
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternClass
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternSequence
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::BindingDeclaration
        ) {
            return Err(PatternFault::Element);
        }
        let lhs_domain =
            ScalarDomain::from(&MatchValue::Read(0_usize.into(), MatchProperty::Fact(prop)));
        let (comparison, fact_val) = match value {
            InlineFactValue::Number(num) if lhs_domain == ScalarDomain::Number => {
                let cmp = match operator.as_ref() {
                    words::EQUAL => Comparison::Equal,
                    words::UNEQUAL => Comparison::Unequal,
                    words::LESS => Comparison::Less,
                    words::AT_MOST => Comparison::AtMost,
                    words::GREATER => Comparison::Greater,
                    words::AT_LEAST => Comparison::AtLeast,
                    _ => return Err(PatternFault::Element),
                };
                (cmp, StructuralFactValue::Number(*num))
            }
            InlineFactValue::Bytes(word) if lhs_domain == ScalarDomain::Text => {
                let cmp = match operator.as_ref() {
                    words::EQUAL => Comparison::Equal,
                    words::UNEQUAL => Comparison::Unequal,
                    words::LESS => Comparison::Less,
                    words::AT_MOST => Comparison::AtMost,
                    words::GREATER => Comparison::Greater,
                    words::AT_LEAST => Comparison::AtLeast,
                    words::MATCHES
                        if FactRegexEligibility::from(prop) == FactRegexEligibility::Allowed =>
                    {
                        Comparison::Matches
                    }
                    words::EXCLUDES
                        if FactRegexEligibility::from(prop) == FactRegexEligibility::Allowed =>
                    {
                        Comparison::Excludes
                    }
                    _ => return Err(PatternFault::Element),
                };
                (cmp, StructuralFactValue::Bytes(word.clone()))
            }
            InlineFactValue::ByteSet(word_set) if lhs_domain == ScalarDomain::Text => {
                let ResolvedWordSet(values) = ResolvedWordSet::try_from((env.consts, word_set))?;
                let cmp = match operator.as_ref() {
                    words::IN => Comparison::In,
                    op if op
                        .strip_prefix(words::NOT)
                        .is_some_and(|rest| rest.trim() == words::IN) =>
                    {
                        Comparison::NotIn
                    }
                    _ => return Err(PatternFault::Element),
                };
                (cmp, StructuralFactValue::ByteSet(values))
            }
            InlineFactValue::Number(_)
            | InlineFactValue::Bytes(_)
            | InlineFactValue::ByteSet(_) => {
                return Err(PatternFault::Element);
            }
        };
        Ok(Self(StructuralTest::Fact {
            property: prop,
            comparison,
            value: fact_val,
        }))
    }
}

/// Apply operator tag/spelling constraints onto a non-token shape's test list.
struct AppliedOpTest;

impl TryFrom<(&PropertyEnv<'_>, &NodeProperty, &mut Vec<StructuralTest>)> for AppliedOpTest {
    type Error = PatternFault;

    fn try_from(
        (env, property, tests): (&PropertyEnv<'_>, &NodeProperty, &mut Vec<StructuralTest>),
    ) -> Result<Self, Self::Error> {
        let resolve_kind = |word: &WordText| -> Result<KindBits, PatternFault> {
            let index = env
                .vocabulary
                .kinds
                .iter()
                .position(|item| item.as_ref() == word.as_ref())
                .ok_or_else(|| PatternFault::Kind(word.clone()))?;
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            Ok(KindBits::from(code))
        };
        let refine_tag = |out: &mut Vec<StructuralTest>, wanted: &[KindBits]| {
            if let Some(StructuralTest::Tag(tags)) = out
                .iter_mut()
                .find(|constraint| matches!(constraint, StructuralTest::Tag(_)))
            {
                let mut sorted = wanted.to_vec();
                sorted.sort_unstable();
                tags.retain(|kind| sorted.binary_search(kind).is_ok());
            } else {
                out.push(StructuralTest::Tag(wanted.to_vec()));
            }
        };
        match property {
            NodeProperty::Op(word) => {
                if let Ok(kind) = resolve_kind(word) {
                    refine_tag(tests, &[kind]);
                } else {
                    let CheckedOpSpellings(spellings) =
                        CheckedOpSpellings::try_from((env.vocabulary, std::slice::from_ref(word)))?;
                    tests.push(StructuralTest::OpSpelling(spellings));
                }
            }
            NodeProperty::OpIn(word_set) => {
                let ResolvedWordSet(words) = ResolvedWordSet::try_from((env.consts, word_set))?;
                let resolved_kinds: Result<Vec<_>, _> = words.iter().map(resolve_kind).collect();
                if let Ok(kinds) = resolved_kinds {
                    refine_tag(tests, &kinds);
                } else {
                    let CheckedOpSpellings(spellings) =
                        CheckedOpSpellings::try_from((env.vocabulary, words.as_slice()))?;
                    tests.push(StructuralTest::OpSpelling(spellings));
                }
            }
            NodeProperty::OpNotIn(word_set) => {
                let ResolvedWordSet(words) = ResolvedWordSet::try_from((env.consts, word_set))?;
                let CheckedOpSpellings(spellings) =
                    CheckedOpSpellings::try_from((env.vocabulary, words.as_slice()))?;
                tests.push(StructuralTest::ExcludeOpSpelling(spellings));
            }
            NodeProperty::Matches(_)
            | NodeProperty::Excludes(_)
            | NodeProperty::Capture(_)
            | NodeProperty::Source(_)
            | NodeProperty::SourceIn(_)
            | NodeProperty::SourceNotIn(_)
            | NodeProperty::StartsWith(_)
            | NodeProperty::NotStartsWith(_)
            | NodeProperty::EndsWith(_)
            | NodeProperty::NotEndsWith(_)
            | NodeProperty::Text(_)
            | NodeProperty::StartLine(_)
            | NodeProperty::LineHead
            | NodeProperty::Fact { .. }
            | NodeProperty::Join { .. }
            | NodeProperty::Param { .. } => return Err(PatternFault::Element),
        }
        Ok(Self)
    }
}

/// Whether a shape targets only lexical tokens (disallowing node-only `op` predicates).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapeTokenKind {
    /// Shape matches only lexical tokens.
    TokenOnly,
    /// Shape may match grammar nodes or lines/files.
    NonToken,
}

/// Validate and attach one binding-local `NodeProperty` onto `shape`.
fn apply_one_property(
    env: &PropertyEnv<'_>,
    test: &NodeProperty,
    shape: &mut StructuralMatch,
    token_kind: ShapeTokenKind,
) -> Result<(), PatternFault> {
    if !matches!(
        shape.element,
        MatchElement::Token | MatchElement::Line | MatchElement::File
    ) && matches!(
        test,
        NodeProperty::Matches(_) | NodeProperty::Excludes(_) | NodeProperty::Capture(_)
    ) {
        return Err(PatternFault::Element);
    }
    let predicate = match test {
        NodeProperty::Matches(word) => StructuralTest::Matches(word.clone()),
        NodeProperty::Excludes(word) => StructuralTest::Excludes(word.clone()),
        NodeProperty::Capture(word) if shape.capture != CaptureMode::Local => {
            StructuralTest::Capture(word.clone())
        }
        NodeProperty::Source(bytes) | NodeProperty::Text(bytes) => {
            StructuralTest::Source(bytes.clone())
        }
        NodeProperty::SourceIn(word_set) => {
            let ResolvedWordSet(words) = ResolvedWordSet::try_from((env.consts, word_set))?;
            StructuralTest::SourceOneOf(words)
        }
        NodeProperty::SourceNotIn(word_set) => {
            let ResolvedWordSet(words) = ResolvedWordSet::try_from((env.consts, word_set))?;
            StructuralTest::ExcludeSourceOneOf(words)
        }
        NodeProperty::StartsWith(word) => StructuralTest::StartsWith(word.clone()),
        NodeProperty::NotStartsWith(word) => StructuralTest::NotStartsWith(word.clone()),
        NodeProperty::EndsWith(word) => StructuralTest::EndsWith(word.clone()),
        NodeProperty::NotEndsWith(word) => StructuralTest::NotEndsWith(word.clone()),
        NodeProperty::Op(_) | NodeProperty::OpIn(_) | NodeProperty::OpNotIn(_)
            if token_kind == ShapeTokenKind::NonToken =>
        {
            let AppliedOpTest = AppliedOpTest::try_from((env, test, &mut shape.tests))?;
            return Ok(());
        }
        NodeProperty::LineHead => StructuralTest::LineHead,
        NodeProperty::StartLine(value) => {
            let Ok(line) = usize::try_from(i64::from(*value)) else {
                return Err(PatternFault::Range);
            };
            StructuralTest::Line(Count::from(line))
        }
        NodeProperty::Fact {
            property,
            operator,
            value,
        } => LoweredFactTest::try_from((env, property, operator, value))?.0,
        NodeProperty::Join {
            self_prop,
            operator,
            other,
            other_prop,
        } => LoweredJoinTest::try_from((env, self_prop, operator, other, other_prop))?.0,
        NodeProperty::Param { param, .. } => {
            return Err(PatternFault::Definition(param.clone()));
        }
        NodeProperty::Capture(_)
        | NodeProperty::Op(_)
        | NodeProperty::OpIn(_)
        | NodeProperty::OpNotIn(_) => {
            return Err(PatternFault::Element);
        }
    };
    shape.tests.push(predicate);
    Ok(())
}

/// Proof that all local properties on a `StructuralMatch` have been validated and attached.
pub(in crate::pattern_plan) struct AppliedProperties;

impl TryFrom<(&PropertyEnv<'_>, &[NodeProperty], &mut StructuralMatch)> for AppliedProperties {
    type Error = PatternFault;

    fn try_from(
        (env, properties, shape): (&PropertyEnv<'_>, &[NodeProperty], &mut StructuralMatch),
    ) -> Result<Self, Self::Error> {
        let token_kind = if shape.element == MatchElement::Token
            || (!shape.kinds.is_empty()
                && shape
                    .kinds
                    .iter()
                    .all(|kind| usize::from(u16::from(*kind)) >= usize::from(env.node_count)))
        {
            ShapeTokenKind::TokenOnly
        } else {
            ShapeTokenKind::NonToken
        };
        for test in properties {
            apply_one_property(env, test, shape, token_kind)?;
        }
        Ok(Self)
    }
}
