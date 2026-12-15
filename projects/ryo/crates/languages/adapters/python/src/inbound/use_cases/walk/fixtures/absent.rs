//! Absent-relation proof: a relation the walk does not fill is refused with `AbsenceCause::NotYetRead`.
use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::{contracts, walking};
use ryo_language::{
    AbsenceCause, Dictionary, FactAnswer, FactSource as _, FileTrees, Fillers, ParsedFile,
    ParsedVisitServicePort, Relation, WalkError,
};

/// Visitor capturing the `FactAnswer` for a single relation.
struct AnswerVisitor<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Relation to query.
    relation: Relation,
    /// Shared words dictionary.
    words: &'a mut Dictionary,
    /// Recorded answer.
    answer: Option<FactAnswer>,
}

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for AnswerVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let demand = walking::whole_demand(self.relation);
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
    let walk = contracts::walk();
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
        PythonWalkScratch::default(),
    );
    let mut words = walking::walk_words(&walk).map_err(|_err| WalkError::Library)?;
    let mut visitor = AnswerVisitor {
        worker: &walk,
        relation,
        words: &mut words,
        answer: None,
    };
    walking::walked_with(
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
