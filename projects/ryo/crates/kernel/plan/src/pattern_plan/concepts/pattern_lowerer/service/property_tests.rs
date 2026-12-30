//! Lowering of individual binding-local `NodeProperty` predicates and `const` sets.

use super::super::types::{FactRegexEligibility, JoinPropertySupport, PropertyEnv, ShapeTokenKind};
use super::scalar_domain;
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, PatternFault,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{KindBits, SyntaxProperty};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, InlineFactValue, NodeProperty, TupleWordSet, WordSet,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Resolve a non-empty string set from either an inline list or a `const` alias.
pub(super) fn resolve_word_set(
    consts: &[ConstDefinition],
    set: &WordSet,
) -> Result<Vec<WordText>, PatternFault> {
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
    Ok(values.clone())
}

/// Resolve a non-empty fixed-arity tuple table from an inline list or `const` alias.
pub(super) fn resolve_tuple_set(
    consts: &[ConstDefinition],
    set: &TupleWordSet,
) -> Result<Vec<Vec<WordText>>, PatternFault> {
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
    Ok(rows.clone())
}

/// Classify whether a `MatchProperty` is supported by inline correlated join evaluation.
fn join_property_support(property: MatchProperty) -> JoinPropertySupport {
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
        | MatchProperty::FileReadable => JoinPropertySupport::Unsupported,
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => JoinPropertySupport::Supported,
    }
}

/// Lower one inline correlated join predicate (`NodeProperty::Join`).
fn lower_join_test(
    env: &PropertyEnv<'_>,
    self_prop_word: &WordText,
    operator: &WordText,
    other: &WordText,
    other_prop_word: &WordText,
) -> Result<StructuralTest, PatternFault> {
    let canonical = match env.aliases.get(other) {
        Some(target) => target,
        None => other,
    };
    if !env.visible.contains(canonical) && !env.visible.contains(other) {
        return Err(PatternFault::Binding(other.clone()));
    }
    let other_slot = env
        .names
        .iter()
        .position(|name| name == canonical)
        .ok_or_else(|| PatternFault::Binding(other.clone()))?;
    let self_prop = scalar_domain::bind_property(self_prop_word)?;
    let other_prop = scalar_domain::bind_property(other_prop_word)?;
    if join_property_support(self_prop) != JoinPropertySupport::Supported
        || join_property_support(other_prop) != JoinPropertySupport::Supported
    {
        return Err(PatternFault::Element);
    }
    let lhs_domain = scalar_domain::classify_domain(&MatchValue::Read(0_usize.into(), self_prop));
    let rhs_domain = scalar_domain::classify_domain(&MatchValue::Read(0_usize.into(), other_prop));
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
    Ok(StructuralTest::Join {
        other_slot: other_slot.into(),
        other_prop,
        self_prop,
        comparison,
    })
}

/// Lower one inline syntax-property predicate (`NodeProperty::Fact`).
fn lower_fact_test(
    env: &PropertyEnv<'_>,
    property: &WordText,
    operator: &WordText,
    value: &InlineFactValue,
) -> Result<StructuralTest, PatternFault> {
    let MatchProperty::Fact(prop) = scalar_domain::bind_property(property)? else {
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
    let lhs_domain = scalar_domain::classify_domain(&MatchValue::Read(
        0_usize.into(),
        MatchProperty::Fact(prop),
    ));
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
                    if scalar_domain::fact_regex_eligibility(prop)
                        == FactRegexEligibility::Allowed =>
                {
                    Comparison::Matches
                }
                words::EXCLUDES
                    if scalar_domain::fact_regex_eligibility(prop)
                        == FactRegexEligibility::Allowed =>
                {
                    Comparison::Excludes
                }
                _ => return Err(PatternFault::Element),
            };
            (cmp, StructuralFactValue::Bytes(word.clone()))
        }
        InlineFactValue::ByteSet(word_set) if lhs_domain == ScalarDomain::Text => {
            let values = resolve_word_set(env.consts, word_set)?;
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
        InlineFactValue::Number(_) | InlineFactValue::Bytes(_) | InlineFactValue::ByteSet(_) => {
            return Err(PatternFault::Element);
        }
    };
    Ok(StructuralTest::Fact {
        property: prop,
        comparison,
        value: fact_val,
    })
}

/// Apply operator tag or spelling constraints onto a non-token shape's test list.
pub(super) fn apply_op_test(
    env: &PropertyEnv<'_>,
    property: &NodeProperty,
    tests: &mut Vec<StructuralTest>,
) -> Result<(), PatternFault> {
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
                let spellings =
                    scalar_domain::check_op_spellings(env.vocabulary, std::slice::from_ref(word))?;
                tests.push(StructuralTest::OpSpelling(spellings));
            }
        }
        NodeProperty::OpIn(word_set) => {
            let word_list = resolve_word_set(env.consts, word_set)?;
            let resolved_kinds: Result<Vec<_>, _> = word_list.iter().map(resolve_kind).collect();
            if let Ok(kinds) = resolved_kinds {
                refine_tag(tests, &kinds);
            } else {
                let spellings =
                    scalar_domain::check_op_spellings(env.vocabulary, word_list.as_slice())?;
                tests.push(StructuralTest::OpSpelling(spellings));
            }
        }
        NodeProperty::OpNotIn(word_set) => {
            let word_list = resolve_word_set(env.consts, word_set)?;
            let spellings =
                scalar_domain::check_op_spellings(env.vocabulary, word_list.as_slice())?;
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
    Ok(())
}

/// Validate and attach one binding-local `NodeProperty` onto `shape`.
pub(super) fn apply_one_property(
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
            StructuralTest::SourceOneOf(resolve_word_set(env.consts, word_set)?)
        }
        NodeProperty::SourceNotIn(word_set) => {
            StructuralTest::ExcludeSourceOneOf(resolve_word_set(env.consts, word_set)?)
        }
        NodeProperty::StartsWith(word) => StructuralTest::StartsWith(word.clone()),
        NodeProperty::NotStartsWith(word) => StructuralTest::NotStartsWith(word.clone()),
        NodeProperty::EndsWith(word) => StructuralTest::EndsWith(word.clone()),
        NodeProperty::NotEndsWith(word) => StructuralTest::NotEndsWith(word.clone()),
        NodeProperty::Op(_) | NodeProperty::OpIn(_) | NodeProperty::OpNotIn(_)
            if token_kind == ShapeTokenKind::NonToken =>
        {
            return apply_op_test(env, test, &mut shape.tests);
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
        } => lower_fact_test(env, property, operator, value)?,
        NodeProperty::Join {
            self_prop,
            operator,
            other,
            other_prop,
        } => lower_join_test(env, self_prop, operator, other, other_prop)?,
        NodeProperty::Param { param, .. } => return Err(PatternFault::Definition(param.clone())),
        NodeProperty::Capture(_)
        | NodeProperty::Op(_)
        | NodeProperty::OpIn(_)
        | NodeProperty::OpNotIn(_) => return Err(PatternFault::Element),
    };
    shape.tests.push(predicate);
    Ok(())
}
