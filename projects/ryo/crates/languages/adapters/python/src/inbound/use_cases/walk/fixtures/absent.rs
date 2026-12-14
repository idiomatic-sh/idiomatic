//! Absent-relation proof: a relation the walk does not fill is refused with `AbsenceCause::NotYetRead`.

use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{walk_words, walked_with, whole_demand};
use ryo_language::{AbsenceCause, Dictionary, FactAnswer, FactSource as _, Relation, WalkError};

/// Visitor capturing the `FactAnswer` for a single relation.
struct AnswerVisitor<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Relation to query.
    relation: Relation,
    /// Shared words dictionary.
    words: &'a mut Dictionary<QuietKit>,
    /// Recorded answer.
    answer: Option<FactAnswer>,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for AnswerVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let demand = whole_demand(self.relation);
        self.answer = Some(facts.fill(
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
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        PythonWalkScratch::default(),
    );
    let mut words = walk_words(&walk).map_err(|_err| WalkError::Library)?;
    let mut visitor = AnswerVisitor {
        worker: &walk,
        relation,
        words: &mut words,
        answer: None,
    };
    walked_with(
        &walk,
        "input.py",
        b"x = 1\nprint(x)\n",
        &mut table,
        &mut scratch,
        &mut visitor,
    )?;
    match visitor.answer {
        Some(FactAnswer::Refused(AbsenceCause::NotYetRead)) => Ok(String::new()),
        other => Ok(format!("expected Refused(NotYetRead), got {other:?}")),
    }
}
