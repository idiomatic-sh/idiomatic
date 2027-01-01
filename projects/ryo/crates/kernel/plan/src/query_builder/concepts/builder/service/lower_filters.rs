//! Stage-1 operator/property/domain classification, inline fact tests, `FileFilter`, and `SuppressionPolicy` lowering.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::{FactComparison, FactProperty};
use super::super::super::super::types::{
    FactInlineTest, FileFilter, FileFlagFilter, OrderComparison, RegexPolarity, SetMembership,
    SuppressionPolicy, SuppressionScope,
};
use super::super::types::{BuilderTextSlice, BuilderValidationCache, DirectiveVerdict, SlotTable};
use super::verify;
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchCondition, MatchProperty, MatchValue, PolicyRequest,
    PolicyScope, StructuralFactValue, StructuralTest,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

/// Map closed `OrderComparison` to canonical `Comparison`.
pub(super) const fn lower_order_cmp(cmp: OrderComparison) -> Comparison {
    match cmp {
        OrderComparison::Equal => Comparison::Equal,
        OrderComparison::Unequal => Comparison::Unequal,
        OrderComparison::Less => Comparison::Less,
        OrderComparison::AtMost => Comparison::AtMost,
        OrderComparison::Greater => Comparison::Greater,
        OrderComparison::AtLeast => Comparison::AtLeast,
    }
}

/// Map closed `FactComparison` to canonical `Comparison`.
pub(super) const fn lower_fact_cmp(cmp: FactComparison) -> Comparison {
    match cmp {
        FactComparison::Equal => Comparison::Equal,
        FactComparison::Unequal => Comparison::Unequal,
        FactComparison::Less => Comparison::Less,
        FactComparison::AtMost => Comparison::AtMost,
        FactComparison::Greater => Comparison::Greater,
        FactComparison::AtLeast => Comparison::AtLeast,
        FactComparison::Matches => Comparison::Matches,
        FactComparison::Excludes => Comparison::Excludes,
        FactComparison::In => Comparison::In,
        FactComparison::NotIn => Comparison::NotIn,
        FactComparison::StartsWith => Comparison::StartsWith,
        FactComparison::NotStartsWith => Comparison::NotStartsWith,
        FactComparison::EndsWith => Comparison::EndsWith,
        FactComparison::NotEndsWith => Comparison::NotEndsWith,
        FactComparison::Glob => Comparison::Glob,
        FactComparison::NotGlob => Comparison::NotGlob,
    }
}

/// Map `FactProperty` to canonical `MatchProperty`.
pub(super) const fn lower_property(prop: FactProperty) -> MatchProperty {
    match prop {
        FactProperty::Fact(syntax) => MatchProperty::Fact(syntax),
        FactProperty::File => MatchProperty::File,
        FactProperty::FileLines => MatchProperty::FileLines,
        FactProperty::FileExecutable => MatchProperty::FileExecutable,
        FactProperty::FileModule => MatchProperty::FileModule,
        FactProperty::FileReadable => MatchProperty::FileReadable,
        FactProperty::Text => MatchProperty::Text,
        FactProperty::Op => MatchProperty::Op,
        FactProperty::FieldIndex => MatchProperty::FieldIndex,
        FactProperty::Start => MatchProperty::Start,
        FactProperty::End => MatchProperty::End,
        FactProperty::Line => MatchProperty::Line,
        FactProperty::EndLine => MatchProperty::EndLine,
        FactProperty::Column => MatchProperty::Column,
    }
}

/// Classify the compile-time scalar domain of a `SyntaxProperty`.
pub(super) const fn syntax_property_domain(prop: SyntaxProperty) -> ScalarDomain {
    match prop {
        SyntaxProperty::ExpressionKey => ScalarDomain::Expression,
        SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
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
        | SyntaxProperty::DecorationArguments => ScalarDomain::Text,
        SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::FlowPath => ScalarDomain::Number,
    }
}

/// Classify the compile-time scalar domain of a `FactProperty`.
pub(super) const fn fact_property_domain(prop: FactProperty) -> ScalarDomain {
    match prop {
        FactProperty::Fact(syntax) => syntax_property_domain(syntax),
        FactProperty::File | FactProperty::FileModule | FactProperty::Text | FactProperty::Op => {
            ScalarDomain::Text
        }
        FactProperty::FileLines
        | FactProperty::FileExecutable
        | FactProperty::FileReadable
        | FactProperty::FieldIndex
        | FactProperty::Start
        | FactProperty::End
        | FactProperty::Line
        | FactProperty::EndLine
        | FactProperty::Column => ScalarDomain::Number,
    }
}

/// Check whether `prop` is eligible for inline regex predicates (bounded leaf string facts only).
const fn is_regex_eligible_fact(prop: SyntaxProperty) -> DirectiveVerdict {
    match prop {
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix => DirectiveVerdict::Valid,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => DirectiveVerdict::Invalid,
    }
}

/// Lower one domain-typed `FactInlineTest` into a canonical `StructuralTest::Fact`.
pub(super) fn lower_inline_fact(test: &FactInlineTest) -> Result<StructuralTest, QueryBuildError> {
    match test {
        FactInlineTest::Text {
            property,
            comparison,
            value,
        } => {
            if syntax_property_domain(*property) != ScalarDomain::Text {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(StructuralTest::Fact {
                property: *property,
                comparison: lower_order_cmp(*comparison),
                value: StructuralFactValue::Bytes(WordText::from(value.as_ref())),
            })
        }
        FactInlineTest::TextSet {
            property,
            membership,
            values,
        } => {
            if syntax_property_domain(*property) != ScalarDomain::Text || values.is_empty() {
                return Err(QueryBuildError::InvalidExpression);
            }
            let comparison = match membership {
                SetMembership::In => Comparison::In,
                SetMembership::NotIn => Comparison::NotIn,
            };
            Ok(StructuralTest::Fact {
                property: *property,
                comparison,
                value: StructuralFactValue::ByteSet(
                    values.iter().map(|v| WordText::from(v.as_ref())).collect(),
                ),
            })
        }
        FactInlineTest::Number {
            property,
            comparison,
            value,
        } => {
            if syntax_property_domain(*property) != ScalarDomain::Number {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(StructuralTest::Fact {
                property: *property,
                comparison: lower_order_cmp(*comparison),
                value: StructuralFactValue::Number(Integer::from(i64::from(*value))),
            })
        }
        FactInlineTest::Pattern {
            property,
            polarity,
            pattern,
        } => {
            if is_regex_eligible_fact(*property) != DirectiveVerdict::Valid {
                return Err(QueryBuildError::InvalidExpression);
            }
            let comparison = match polarity {
                RegexPolarity::Matches => Comparison::Matches,
                RegexPolarity::Excludes => Comparison::Excludes,
            };
            Ok(StructuralTest::Fact {
                property: *property,
                comparison,
                value: StructuralFactValue::Bytes(WordText::from(pattern.as_ref())),
            })
        }
    }
}

impl<'a> BuilderValidationCache<'a> {
    /// Verify a directive regex via HIR once per compile pass, caching only valid patterns.
    pub(super) fn verify_directive(
        &mut self,
        pattern: BuilderTextSlice<'a>,
    ) -> Result<(), QueryBuildError> {
        if self.verified_directives.contains(&pattern) {
            return Ok(());
        }
        if verify::verify_directive_regex(pattern) != DirectiveVerdict::Valid {
            return Err(QueryBuildError::InvalidDirectiveGrammar);
        }
        self.verified_directives.extend([pattern]);
        Ok(())
    }
}

impl<'a> SlotTable<'a> {
    /// Lower a `SuppressionPolicy` into canonical `EmissionPolicy`, validating directive grammars via HIR.
    pub(super) fn lower_suppression<'s: 'a>(
        &mut self,
        policy: &'s SuppressionPolicy,
        cache: &mut BuilderValidationCache<'s>,
    ) -> Result<EmissionPolicy, QueryBuildError> {
        match policy {
            SuppressionPolicy::None => Ok(EmissionPolicy::Unconditional),
            SuppressionPolicy::Scoped { argument, scope } => {
                if argument.as_ref().trim().is_empty() {
                    return Err(QueryBuildError::InvalidDirectiveGrammar);
                }
                let owner = match scope {
                    SuppressionScope::Finding => PolicyScope::Finding,
                    SuppressionScope::Binding(name) => PolicyScope::Binding(self.alloc_slot(name)),
                };
                Ok(EmissionPolicy::Suppress(PolicyRequest {
                    argument: WordText::from(argument.as_ref()),
                    owner,
                }))
            }
            SuppressionPolicy::Comments {
                rules,
                directive,
                entry,
            } => {
                if rules.is_empty() {
                    return Err(QueryBuildError::InvalidDirectiveGrammar);
                }
                cache.verify_directive(BuilderTextSlice(directive.as_ref()))?;
                Ok(EmissionPolicy::Comments {
                    rules: rules
                        .iter()
                        .map(|r| WordText::from(r.as_ref()))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    directive: WordText::from(directive.as_ref()),
                    entry: WordText::from(entry.as_ref()),
                })
            }
            SuppressionPolicy::AuditComments {
                rules,
                directive,
                entry,
            } => {
                cache.verify_directive(BuilderTextSlice(directive.as_ref()))?;
                Ok(EmissionPolicy::AuditComments {
                    rules: rules
                        .iter()
                        .map(|r| WordText::from(r.as_ref()))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    directive: WordText::from(directive.as_ref()),
                    entry: WordText::from(entry.as_ref()),
                })
            }
        }
    }
}

/// Lower a `FileFilter` into canonical Stage-0-liftable `MatchCondition`s on `Slot(0)`.
pub(super) fn lower_file_filter(filter: &FileFilter) -> Vec<MatchCondition> {
    let cap = 5_usize
        + filter.path_matches.len()
        + filter.path_excludes.len()
        + filter.path_prefixes.len()
        + filter.path_suffixes.len();
    let mut out = Vec::with_capacity(cap);
    let file_read = || MatchValue::Read(Count::ZERO, MatchProperty::File);
    match filter.path_globs.as_slice() {
        [] => {}
        [single] => out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::Glob,
            right: MatchValue::Bytes(WordText::from(single.as_ref())),
        }),
        many => out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::Glob,
            right: MatchValue::ByteSet(many.iter().map(|g| WordText::from(g.as_ref())).collect()),
        }),
    }
    match filter.exclude_path_globs.as_slice() {
        [] => {}
        [single] => out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::NotGlob,
            right: MatchValue::Bytes(WordText::from(single.as_ref())),
        }),
        many => out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::NotGlob,
            right: MatchValue::ByteSet(many.iter().map(|g| WordText::from(g.as_ref())).collect()),
        }),
    }
    for pat in &filter.path_matches {
        out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::Matches,
            right: MatchValue::Bytes(WordText::from(pat.as_ref())),
        });
    }
    for pat in &filter.path_excludes {
        out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::Excludes,
            right: MatchValue::Bytes(WordText::from(pat.as_ref())),
        });
    }
    for prefix in &filter.path_prefixes {
        out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::StartsWith,
            right: MatchValue::Bytes(WordText::from(prefix.as_ref())),
        });
    }
    for suffix in &filter.path_suffixes {
        out.push(MatchCondition {
            left: file_read(),
            comparison: Comparison::EndsWith,
            right: MatchValue::Bytes(WordText::from(suffix.as_ref())),
        });
    }
    match filter.executable {
        FileFlagFilter::Any => {}
        FileFlagFilter::Required => out.push(MatchCondition {
            left: MatchValue::Read(Count::ZERO, MatchProperty::FileExecutable),
            comparison: Comparison::Equal,
            right: MatchValue::Number(Integer::from(1_i64)),
        }),
        FileFlagFilter::Forbidden => out.push(MatchCondition {
            left: MatchValue::Read(Count::ZERO, MatchProperty::FileExecutable),
            comparison: Comparison::Equal,
            right: MatchValue::Number(Integer::from(0_i64)),
        }),
    }
    match filter.readable {
        FileFlagFilter::Any => {}
        FileFlagFilter::Required => out.push(MatchCondition {
            left: MatchValue::Read(Count::ZERO, MatchProperty::FileReadable),
            comparison: Comparison::Equal,
            right: MatchValue::Number(Integer::from(1_i64)),
        }),
        FileFlagFilter::Forbidden => out.push(MatchCondition {
            left: MatchValue::Read(Count::ZERO, MatchProperty::FileReadable),
            comparison: Comparison::Equal,
            right: MatchValue::Number(Integer::from(0_i64)),
        }),
    }
    let module_read = || MatchValue::Read(Count::ZERO, MatchProperty::FileModule);
    match filter.module_globs.as_slice() {
        [] => {}
        [single] => out.push(MatchCondition {
            left: module_read(),
            comparison: Comparison::Glob,
            right: MatchValue::Bytes(WordText::from(single.as_ref())),
        }),
        many => out.push(MatchCondition {
            left: module_read(),
            comparison: Comparison::Glob,
            right: MatchValue::ByteSet(many.iter().map(|g| WordText::from(g.as_ref())).collect()),
        }),
    }
    out
}
