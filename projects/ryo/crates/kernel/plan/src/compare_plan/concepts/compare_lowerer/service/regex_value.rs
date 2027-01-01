//! Per-test and per-condition regex/glob validation for Stage-1 `MatchClause`s.

use super::super::super::super::errors::ComparePlanError;
use super::super::schema::PlanTextSlice;
use super::super::types::PatternValidationCache;
use crate::pattern_plan::types::{
    Comparison, MatchCondition, MatchValue, Series, StructuralFactValue, StructuralTest,
};

impl PatternValidationCache {
    /// Verify that all regex literals inside one `MatchValue` compile cleanly.
    fn validate_match_value_regexes(&mut self, val: &MatchValue) -> Result<(), ComparePlanError> {
        let mut stack = vec![val];
        while let Some(cur) = stack.pop() {
            match cur {
                MatchValue::CountMatches(inner, pattern)
                | MatchValue::DistinctMatches(inner, pattern) => {
                    self.validate_byte_regex(PlanTextSlice(pattern.as_ref()))?;
                    stack.push(inner);
                }
                MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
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

    /// Verify that all regex and glob literals inside one `MatchCondition` compile cleanly.
    pub(super) fn validate_match_condition_regexes(
        &mut self,
        cond: &MatchCondition,
    ) -> Result<(), ComparePlanError> {
        self.validate_match_value_regexes(&cond.left)?;
        self.validate_match_value_regexes(&cond.right)?;
        match cond.comparison {
            Comparison::Matches | Comparison::Excludes => {
                if let MatchValue::Bytes(pattern) = &cond.right {
                    self.validate_byte_regex(PlanTextSlice(pattern.as_ref()))?;
                }
            }
            Comparison::Glob | Comparison::NotGlob => match &cond.right {
                MatchValue::Bytes(glob) => {
                    self.validate_glob_pattern(PlanTextSlice(glob.as_ref()))?;
                }
                MatchValue::ByteSet(globs) => {
                    self.validate_glob_set(globs.as_slice())?;
                }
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

    /// Verify that any regex or glob literal inside a single `StructuralTest` compiles cleanly.
    pub(super) fn validate_structural_test_regex(
        &mut self,
        test: &StructuralTest,
    ) -> Result<(), ComparePlanError> {
        match test {
            StructuralTest::Matches(pattern)
            | StructuralTest::Excludes(pattern)
            | StructuralTest::Capture(pattern)
            | StructuralTest::Fact {
                comparison: Comparison::Matches | Comparison::Excludes,
                value: StructuralFactValue::Bytes(pattern),
                ..
            } => self.validate_byte_regex(PlanTextSlice(pattern.as_ref())),
            StructuralTest::Fact {
                comparison: Comparison::Glob | Comparison::NotGlob,
                value,
                ..
            } => match value {
                StructuralFactValue::Bytes(glob) => {
                    self.validate_glob_pattern(PlanTextSlice(glob.as_ref()))
                }
                StructuralFactValue::ByteSet(globs) => self.validate_glob_set(globs.as_slice()),
                StructuralFactValue::Number(_) => Ok(()),
            },
            StructuralTest::Fact { .. }
            | StructuralTest::Tag(_)
            | StructuralTest::Op(_)
            | StructuralTest::ExcludeOp(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::ExcludeSource(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Join { .. } => Ok(()),
        }
    }
}
