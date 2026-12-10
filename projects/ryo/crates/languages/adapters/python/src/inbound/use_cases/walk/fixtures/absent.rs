//! Absent-relation proof: a relation the walk does not fill is refused with `AbsenceCause::NotYetRead`.

use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::ColumnSink;
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{walk_words, walked_with, whole_demand};
use ryo_language::{
    AbsenceCause, Dictionary, FactAnswer, FactSource, FileFacts, FileTree, FileVisit, Relation,
    WalkError,
};

/// Visitor capturing the `FactAnswer` for a single relation.
struct AnswerVisitor<'a> {
    /// Relation to query.
    relation: Relation,
    /// Shared words dictionary.
    words: &'a mut Dictionary,
    /// Recorded answer.
    answer: Option<FactAnswer>,
}

impl FileVisit for AnswerVisitor<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let demand = whole_demand(self.relation);
        self.answer = Some(file.facts.fill(
            self.relation,
            &demand,
            self.words,
            &mut ColumnSink::default(),
        ));
    }
}

/// Checks that querying a relation Python does not fill returns `FactAnswer::Refused(NotYetRead)`.
pub(in super::super) fn check_absent(relation: Relation) -> Result<String, WalkError> {
    let walk = python_walk();
    let (mut table, mut scratch) = (FileTree::default(), PythonWalkScratch::default());
    let mut words = walk_words(&walk).map_err(|_err| WalkError::Library)?;
    let mut visitor = AnswerVisitor {
        relation,
        words: &mut words,
        answer: None,
    };
    walked_with(
        &walk,
        "input.py",
        b"x = 1\nprint(x)\n",
        &[relation],
        &mut table,
        &mut scratch,
        &mut visitor,
    )?;
    match visitor.answer {
        Some(FactAnswer::Refused(AbsenceCause::NotYetRead)) => Ok(String::new()),
        other => Ok(format!("expected Refused(NotYetRead), got {other:?}")),
    }
}
