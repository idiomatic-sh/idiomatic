//! Pure self-node `FactCondition` inline folding and iterative `FactExpr`/`FactSeries` capture collection.

use super::super::types::{ExprCaptureItem, FoldScalarDomain, FoldStage, SelectFoldOutcome};
use crate::query_builder::types::{
    CaptureName, FactInlineTest, FileTest, LineNumber, OperatorName, OrderComparison, RegexPattern,
    RegexPolarity, SetMembership,
};
use crate::query_builder::types::{
    FactComparison, FactCondition, FactExpr, FactProperty, FactSeries, LexicalTest, NodeTest,
};
use crate::select::errors::ArenaLowerError;
use ryo_relations::description::types::SyntaxProperty;

/// Classify the scalar domain of a `SyntaxProperty` for inline condition folding.
const fn syntax_property_domain(prop: SyntaxProperty) -> FoldScalarDomain {
    match prop {
        SyntaxProperty::ExpressionKey => FoldScalarDomain::Expression,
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
        | SyntaxProperty::DecorationArguments => FoldScalarDomain::Text,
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
        | SyntaxProperty::FlowPath => FoldScalarDomain::Number,
    }
}

/// Check whether `prop` is a bounded leaf text property eligible for inline regex matching.
const fn is_fact_regex_eligible(prop: SyntaxProperty) -> SetMembership {
    match prop {
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix => SetMembership::In,
        SyntaxProperty::PatternCharacter
        | SyntaxProperty::ExpressionKey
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
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingTarget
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
        | SyntaxProperty::PatternReference => SetMembership::NotIn,
    }
}

/// Try to fold a self-node `FileAnchor` `FactProperty::Text` condition into `FileTest`.
fn fold_file_text_cond(op: FactComparison, rhs: &FactExpr) -> SelectFoldOutcome {
    match (op, rhs) {
        (FactComparison::Equal, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::Text(lit.clone()))
        }
        (FactComparison::Unequal, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::TextNotIn(vec![lit.clone()]))
        }
        (FactComparison::In, FactExpr::TextSet(items)) if !items.is_empty() => {
            SelectFoldOutcome::File(FileTest::TextIn(items.clone()))
        }
        (FactComparison::NotIn, FactExpr::TextSet(items)) if !items.is_empty() => {
            SelectFoldOutcome::File(FileTest::TextNotIn(items.clone()))
        }
        (FactComparison::StartsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::StartsWith(lit.clone()))
        }
        (FactComparison::NotStartsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::NotStartsWith(lit.clone()))
        }
        (FactComparison::EndsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::EndsWith(lit.clone()))
        }
        (FactComparison::NotEndsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::NotEndsWith(lit.clone()))
        }
        (FactComparison::Matches, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::Matches(RegexPattern::from(lit.as_ref())))
        }
        (FactComparison::Excludes, FactExpr::Text(lit)) => {
            SelectFoldOutcome::File(FileTest::Excludes(RegexPattern::from(lit.as_ref())))
        }
        _ => SelectFoldOutcome::Residual,
    }
}

/// Try to fold a self-node `AutoAnchor` or `LineAnchor` `FactProperty::Text` condition into `NodeTest`.
fn fold_auto_text_cond(op: FactComparison, rhs: &FactExpr) -> SelectFoldOutcome {
    match (op, rhs) {
        (FactComparison::Equal, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::Text(lit.clone()))
        }
        (FactComparison::Unequal, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::TextNotIn(vec![lit.clone()]))
        }
        (FactComparison::In, FactExpr::TextSet(items)) if !items.is_empty() => {
            SelectFoldOutcome::Auto(NodeTest::TextIn(items.clone()))
        }
        (FactComparison::NotIn, FactExpr::TextSet(items)) if !items.is_empty() => {
            SelectFoldOutcome::Auto(NodeTest::TextNotIn(items.clone()))
        }
        (FactComparison::StartsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::StartsWith(lit.clone()))
        }
        (FactComparison::NotStartsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::NotStartsWith(lit.clone()))
        }
        (FactComparison::EndsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::EndsWith(lit.clone()))
        }
        (FactComparison::NotEndsWith, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::NotEndsWith(lit.clone()))
        }
        (FactComparison::Matches, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::Matches(RegexPattern::from(lit.as_ref())))
        }
        (FactComparison::Excludes, FactExpr::Text(lit)) => {
            SelectFoldOutcome::Auto(NodeTest::Excludes(RegexPattern::from(lit.as_ref())))
        }
        _ => SelectFoldOutcome::Residual,
    }
}

/// Try to fold a self-node `SyntaxProperty` condition into `NodeTest::Fact(FactInlineTest::*)`.
fn fold_auto_fact_cond(
    property: SyntaxProperty,
    op: FactComparison,
    rhs: &FactExpr,
) -> SelectFoldOutcome {
    if matches!(
        property,
        SyntaxProperty::DecorationItem
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::FlowPath
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternIssue
    ) {
        return SelectFoldOutcome::Residual;
    }
    let domain = syntax_property_domain(property);
    match (op, rhs) {
        (FactComparison::Matches, FactExpr::Text(pat))
            if is_fact_regex_eligible(property) == SetMembership::In =>
        {
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::Pattern {
                property,
                polarity: RegexPolarity::Matches,
                pattern: RegexPattern::from(pat.as_ref()),
            }))
        }
        (FactComparison::Excludes, FactExpr::Text(pat))
            if is_fact_regex_eligible(property) == SetMembership::In =>
        {
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::Pattern {
                property,
                polarity: RegexPolarity::Excludes,
                pattern: RegexPattern::from(pat.as_ref()),
            }))
        }
        (FactComparison::In, FactExpr::TextSet(items))
            if domain == FoldScalarDomain::Text && !items.is_empty() =>
        {
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::TextSet {
                property,
                membership: SetMembership::In,
                values: items.clone(),
            }))
        }
        (FactComparison::NotIn, FactExpr::TextSet(items))
            if domain == FoldScalarDomain::Text && !items.is_empty() =>
        {
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::TextSet {
                property,
                membership: SetMembership::NotIn,
                values: items.clone(),
            }))
        }
        (cmp, FactExpr::Text(lit)) if domain == FoldScalarDomain::Text => {
            let comparison = match cmp {
                FactComparison::Equal => OrderComparison::Equal,
                FactComparison::Unequal => OrderComparison::Unequal,
                FactComparison::Less => OrderComparison::Less,
                FactComparison::AtMost => OrderComparison::AtMost,
                FactComparison::Greater => OrderComparison::Greater,
                FactComparison::AtLeast => OrderComparison::AtLeast,
                FactComparison::Matches
                | FactComparison::Excludes
                | FactComparison::StartsWith
                | FactComparison::NotStartsWith
                | FactComparison::EndsWith
                | FactComparison::NotEndsWith
                | FactComparison::Glob
                | FactComparison::NotGlob
                | FactComparison::In
                | FactComparison::NotIn => return SelectFoldOutcome::Residual,
            };
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::Text {
                property,
                comparison,
                value: lit.clone(),
            }))
        }
        (cmp, FactExpr::Number(num)) if domain == FoldScalarDomain::Number => {
            let comparison = match cmp {
                FactComparison::Equal => OrderComparison::Equal,
                FactComparison::Unequal => OrderComparison::Unequal,
                FactComparison::Less => OrderComparison::Less,
                FactComparison::AtMost => OrderComparison::AtMost,
                FactComparison::Greater => OrderComparison::Greater,
                FactComparison::AtLeast => OrderComparison::AtLeast,
                FactComparison::Matches
                | FactComparison::Excludes
                | FactComparison::StartsWith
                | FactComparison::NotStartsWith
                | FactComparison::EndsWith
                | FactComparison::NotEndsWith
                | FactComparison::Glob
                | FactComparison::NotGlob
                | FactComparison::In
                | FactComparison::NotIn => return SelectFoldOutcome::Residual,
            };
            SelectFoldOutcome::Auto(NodeTest::Fact(FactInlineTest::Number {
                property,
                comparison,
                value: *num,
            }))
        }
        _ => SelectFoldOutcome::Residual,
    }
}

/// Attempt to fold one self-node `FactCondition` when the node carries a `Capture` regex predicate.
pub(super) fn try_fold_captured_self_cond(
    stage: FoldStage,
    self_cap: &CaptureName,
    cond: &FactCondition,
) -> SelectFoldOutcome {
    if matches!(
        &cond.lhs,
        FactExpr::Read(lhs_cap, FactProperty::Text) if lhs_cap == self_cap
    ) {
        return SelectFoldOutcome::Residual;
    }
    try_fold_self_cond(stage, self_cap, cond)
}

/// Attempt to fold one self-node `FactCondition` into an inline `NodeTest` / `FileTest` (shared by Pass 1 & Pass 2).
pub(super) fn try_fold_self_cond(
    stage: FoldStage,
    self_cap: &CaptureName,
    cond: &FactCondition,
) -> SelectFoldOutcome {
    let FactExpr::Read(lhs_cap, prop) = &cond.lhs else {
        return SelectFoldOutcome::Residual;
    };
    if lhs_cap != self_cap {
        return SelectFoldOutcome::Residual;
    }
    let rhs_node = &cond.rhs;
    match stage {
        FoldStage::GlobOnly => SelectFoldOutcome::Residual,
        FoldStage::Contents => {
            if *prop == FactProperty::Text {
                fold_file_text_cond(cond.op, rhs_node)
            } else {
                SelectFoldOutcome::Residual
            }
        }
        FoldStage::Ast | FoldStage::Line => match *prop {
            FactProperty::Text => fold_auto_text_cond(cond.op, rhs_node),
            FactProperty::Op if stage == FoldStage::Ast => match (cond.op, rhs_node) {
                (FactComparison::Equal, FactExpr::Text(op)) => {
                    SelectFoldOutcome::Auto(NodeTest::Op(vec![OperatorName::from(op.as_ref())]))
                }
                (FactComparison::Unequal, FactExpr::Text(op)) => SelectFoldOutcome::Auto(
                    NodeTest::ExcludeOp(vec![OperatorName::from(op.as_ref())]),
                ),
                (FactComparison::In, FactExpr::TextSet(items)) if !items.is_empty() => {
                    SelectFoldOutcome::Auto(NodeTest::Op(
                        items
                            .iter()
                            .map(|item| OperatorName::from(item.as_ref()))
                            .collect(),
                    ))
                }
                (FactComparison::NotIn, FactExpr::TextSet(items)) if !items.is_empty() => {
                    SelectFoldOutcome::Auto(NodeTest::ExcludeOp(
                        items
                            .iter()
                            .map(|item| OperatorName::from(item.as_ref()))
                            .collect(),
                    ))
                }
                _ => SelectFoldOutcome::Residual,
            },
            FactProperty::Line => match (cond.op, rhs_node) {
                (FactComparison::Equal, FactExpr::Number(num)) => {
                    if let Ok(line_no) = usize::try_from(i64::from(*num)) {
                        SelectFoldOutcome::Auto(NodeTest::Line(LineNumber::from(line_no)))
                    } else {
                        SelectFoldOutcome::Residual
                    }
                }
                _ => SelectFoldOutcome::Residual,
            },
            FactProperty::Fact(syntax_prop) => fold_auto_fact_cond(syntax_prop, cond.op, rhs_node),
            FactProperty::Op
            | FactProperty::File
            | FactProperty::FileLines
            | FactProperty::FileExecutable
            | FactProperty::FileModule
            | FactProperty::FileReadable
            | FactProperty::FieldIndex
            | FactProperty::Start
            | FactProperty::End
            | FactProperty::EndLine
            | FactProperty::Column => SelectFoldOutcome::Residual,
        },
    }
}

/// Convert one `NodeTest` into a `LexicalTest` for `LineAnchor`, rejecting AST-only tests.
pub(super) fn auto_test_to_lexical(test: NodeTest) -> Result<LexicalTest, ArenaLowerError> {
    match test {
        NodeTest::Text(lit) => Ok(LexicalTest::Text(lit)),
        NodeTest::TextIn(lits) => Ok(LexicalTest::TextIn(lits)),
        NodeTest::TextNotIn(lits) => Ok(LexicalTest::TextNotIn(lits)),
        NodeTest::StartsWith(lit) => Ok(LexicalTest::StartsWith(lit)),
        NodeTest::NotStartsWith(lit) => Ok(LexicalTest::NotStartsWith(lit)),
        NodeTest::EndsWith(lit) => Ok(LexicalTest::EndsWith(lit)),
        NodeTest::NotEndsWith(lit) => Ok(LexicalTest::NotEndsWith(lit)),
        NodeTest::Line(line) => Ok(LexicalTest::Line(line)),
        NodeTest::LineHead => Ok(LexicalTest::LineHead),
        NodeTest::Matches(pat) => Ok(LexicalTest::Matches(pat)),
        NodeTest::Excludes(pat) => Ok(LexicalTest::Excludes(pat)),
        NodeTest::Capture(pat) => Ok(LexicalTest::Capture(pat)),
        NodeTest::Fact(fact) => Ok(LexicalTest::Fact(fact)),
        NodeTest::Join {
            other,
            other_prop,
            self_prop,
            comparison,
        } => Ok(LexicalTest::Join {
            other,
            other_prop,
            self_prop,
            comparison,
        }),
        NodeTest::Tag(_) | NodeTest::Op(_) | NodeTest::ExcludeOp(_) => {
            Err(ArenaLowerError::InvalidStagePredicate)
        }
    }
}

/// Collect every `CaptureName` referenced anywhere inside `expr` iteratively (zero recursion or loop cloning).
pub(super) fn collect_expr_captures<'a>(expr: &'a FactExpr) -> Vec<&'a CaptureName> {
    let mut captures = Vec::with_capacity(4_usize);
    let mut stack = vec![ExprCaptureItem::Expr(expr)];
    while let Some(item) = stack.pop() {
        match item {
            ExprCaptureItem::Expr(cur) => match cur {
                FactExpr::Path(_)
                | FactExpr::Text(_)
                | FactExpr::TextSet(_)
                | FactExpr::TupleSet(_)
                | FactExpr::Number(_) => {}
                FactExpr::Tuple(items) => {
                    stack.extend(items.iter().map(ExprCaptureItem::Expr));
                }
                FactExpr::Read(cap, _)
                | FactExpr::LeadingGap(cap)
                | FactExpr::TrailingGap(cap)
                | FactExpr::AncestorCount(cap, _)
                | FactExpr::ChildCount(cap, _) => captures.push(cap),
                FactExpr::Between(lhs, rhs) => {
                    captures.push(lhs);
                    captures.push(rhs);
                }
                FactExpr::StripPrefix(inner, _)
                | FactExpr::StripSuffix(inner, _)
                | FactExpr::Lower(inner)
                | FactExpr::NaturalKey(inner)
                | FactExpr::CharLen(inner)
                | FactExpr::CountMatches(inner, _)
                | FactExpr::DistinctMatches(inner, _)
                | FactExpr::FirstInFile(inner)
                | FactExpr::PrevInFile(inner)
                | FactExpr::PriorCountInFile(inner)
                | FactExpr::CountInFile(inner) => {
                    stack.push(ExprCaptureItem::Expr(inner));
                }
                FactExpr::Concat(lhs, rhs)
                | FactExpr::Add(lhs, rhs)
                | FactExpr::Subtract(lhs, rhs) => {
                    stack.push(ExprCaptureItem::Expr(lhs));
                    stack.push(ExprCaptureItem::Expr(rhs));
                }
                FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                    stack.push(ExprCaptureItem::Series(series));
                }
            },
            ExprCaptureItem::Series(series) => match series {
                FactSeries::Start(cap) | FactSeries::Column(cap, _) => {
                    captures.push(cap);
                }
                FactSeries::Difference(lhs, rhs) | FactSeries::PriorMax(lhs, rhs) => {
                    stack.push(ExprCaptureItem::Series(lhs));
                    stack.push(ExprCaptureItem::Series(rhs));
                }
                FactSeries::Value(inner) => {
                    stack.push(ExprCaptureItem::Expr(inner));
                }
            },
        }
    }
    captures
}
