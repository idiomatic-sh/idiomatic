//! Stage-1 `MatchClause` regex and glob validation delegating to compiled regex checks.

use super::{validate_byte_regex, validate_glob_pattern, validate_glob_set};
use crate::compare_plan::errors::ComparePlanError;
use crate::pattern_plan::types::{
    Comparison, EdgePath, EmissionPolicy, MatchClause, MatchCondition, MatchValue, Series,
    StructuralFactValue, StructuralMatch, StructuralTest,
};

/// Validate all regex and glob literals inside one `MatchValue`.
fn validate_match_value_regexes(val: &MatchValue) -> Result<(), ComparePlanError> {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::CountMatches(inner, pattern)
            | MatchValue::DistinctMatches(inner, pattern) => {
                validate_byte_regex(pattern.as_ref())?;
                stack.push(inner);
            }
            MatchValue::Tuple(items) => {
                stack.extend(items.iter().rev());
            }
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => stack.push(inner),
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            )
            | MatchValue::DistinctCount(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            ) => {}
        }
    }
    Ok(())
}

/// Validate regex and glob literals inside one `MatchCondition`.
fn validate_match_condition_regexes(cond: &MatchCondition) -> Result<(), ComparePlanError> {
    validate_match_value_regexes(&cond.left)?;
    validate_match_value_regexes(&cond.right)?;
    match cond.comparison {
        Comparison::Matches | Comparison::Excludes => {
            if let MatchValue::Bytes(pattern) = &cond.right {
                validate_byte_regex(pattern.as_ref())?;
            }
        }
        Comparison::Glob | Comparison::NotGlob => match &cond.right {
            MatchValue::Bytes(glob) => validate_glob_pattern(glob.as_ref())?,
            MatchValue::ByteSet(globs) => validate_glob_set(globs)?,
            MatchValue::Path(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => {}
        },
        Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {}
    }
    Ok(())
}

/// Validate regex literals inside a slice of `StructuralTest`s.
fn validate_structural_tests_regexes(tests: &[StructuralTest]) -> Result<(), ComparePlanError> {
    for test in tests {
        match test {
            StructuralTest::Matches(pattern)
            | StructuralTest::Excludes(pattern)
            | StructuralTest::Capture(pattern)
            | StructuralTest::Fact {
                comparison: Comparison::Matches | Comparison::Excludes,
                value: StructuralFactValue::Bytes(pattern),
                ..
            } => {
                validate_byte_regex(pattern.as_ref())?;
            }
            StructuralTest::Fact {
                comparison: Comparison::Glob | Comparison::NotGlob,
                value,
                ..
            } => match value {
                StructuralFactValue::Bytes(glob) => validate_glob_pattern(glob.as_ref())?,
                StructuralFactValue::ByteSet(globs) => validate_glob_set(globs)?,
                StructuralFactValue::Number(_) => {}
            },
            StructuralTest::Fact { .. }
            | StructuralTest::Tag(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Join { .. } => {}
        }
    }
    Ok(())
}

/// Validate regex literals across all wrapper branches of `through`.
fn validate_through_regexes(through: &EdgePath) -> Result<(), ComparePlanError> {
    if let EdgePath::ThroughAny(branches) = through {
        for branch in branches {
            validate_structural_tests_regexes(&branch.tests)?;
        }
    }
    Ok(())
}

/// Worklist item for iterative `StructuralMatch` regex validation.
enum RegexShapeWork<'a> {
    /// Validate one structural match node and enqueue its edges.
    Shape(&'a StructuralMatch),
    /// Validate wrapper-branch tests attached to an edge.
    Through(&'a EdgePath),
}

/// Validate every regex and glob literal inside a lowered Stage-1 `MatchClause`.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if any structural test, condition, or directive regex
/// fails compilation.
pub(in crate::compare_plan) fn validate_match_clause_regexes(
    clause: &MatchClause,
) -> Result<(), ComparePlanError> {
    let mut stack = vec![RegexShapeWork::Shape(&clause.root)];
    while let Some(item) = stack.pop() {
        match item {
            RegexShapeWork::Through(through) => validate_through_regexes(through)?,
            RegexShapeWork::Shape(cur) => {
                validate_structural_tests_regexes(&cur.tests)?;
                stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                    [
                        RegexShapeWork::Shape(&edge.target),
                        RegexShapeWork::Through(&edge.through),
                    ]
                }));
            }
        }
    }
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| &group.0)
            .flat_map(|branch| branch.iter()),
    ) {
        validate_match_condition_regexes(cond)?;
    }
    match &clause.suppression {
        EmissionPolicy::Comments {
            directive, entry, ..
        }
        | EmissionPolicy::AuditComments {
            directive, entry, ..
        } => {
            validate_byte_regex(directive.as_ref())?;
            validate_byte_regex(entry.as_ref())?;
        }
        EmissionPolicy::Unconditional | EmissionPolicy::Suppress(_) => {}
    }
    Ok(())
}
