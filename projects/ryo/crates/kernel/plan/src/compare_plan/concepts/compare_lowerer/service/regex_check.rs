//! Stage-1 `MatchClause` regex and glob validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::schema::PlanTextSlice;
use super::super::types::RegexShapeWork;
use super::{regex_glob, regex_value};
use crate::pattern_plan::types::{EdgePath, EmissionPolicy, MatchClause};

/// Verify that every regex and glob literal inside a lowered Stage-1 `MatchClause` compiles cleanly.
pub(super) fn validate_match_clause_regexes(clause: &MatchClause) -> Result<(), ComparePlanError> {
    let mut stack = vec![RegexShapeWork::Shape(&clause.root)];
    while let Some(item) = stack.pop() {
        match item {
            RegexShapeWork::Test(test) => regex_value::validate_structural_test_regex(test)?,
            RegexShapeWork::Shape(cur) => {
                stack.extend(cur.tests.iter().rev().map(RegexShapeWork::Test));
                stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                    let branch_iter = match &edge.through {
                        EdgePath::ThroughAny(branches) => branches.as_slice(),
                        EdgePath::Direct | EdgePath::Outside(_) | EdgePath::Through(_) => &[],
                    };
                    std::iter::once(RegexShapeWork::Shape(&edge.target)).chain(
                        branch_iter
                            .iter()
                            .flat_map(|branch| branch.tests.iter().map(RegexShapeWork::Test)),
                    )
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
        regex_value::validate_match_condition_regexes(cond)?;
    }
    match &clause.suppression {
        EmissionPolicy::Comments {
            directive, entry, ..
        }
        | EmissionPolicy::AuditComments {
            directive, entry, ..
        } => {
            regex_glob::validate_byte_regex(PlanTextSlice(directive.as_ref()))?;
            regex_glob::validate_byte_regex(PlanTextSlice(entry.as_ref()))?;
        }
        EmissionPolicy::Unconditional | EmissionPolicy::Suppress(_) => {}
    }
    Ok(())
}
