//! Absent-relation proof: a relation the walk does not fill is refused with `AbsenceCause::NotYetRead`.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::{contract as walking, contracts};
use ryo_language::AbsenceCause;
use ryo_language::Dictionary;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;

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
        let policies = contracts::policies(QuietKit);
        let bound = contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        let demand = walking::whole_demand(self.relation);
        self.answer = Some(contracts::fill(
            &mut facts,
            self.relation,
            &demand,
            self.words,
            &mut ColumnSink::default(),
        ));
    }
}

/// Checks that querying a relation Python does not fill returns `FactAnswer::Refused(NotYetRead)`.
fn check_absent(relation: Relation) -> Result<String, WalkError> {
    let walk = contracts::walk();
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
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

#[derive(Clone, Copy, Debug)]
enum Given {
    /// Querying an unsupported relation returns `Refused(NotYetRead)`.
    AbsentRelation(Relation),
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_relation_the_walk_does_not_read_is_answered_as_not_read"),
    word: Word::Succeeds,
    input: || Given::AbsentRelation(Relation::FilesystemFile),
    expect: Expect::Value(String::new()),
}];
fn subject(asked: Input) -> Result<Value, Failure> {
    match asked {
        Given::AbsentRelation(relation) => check_absent(relation),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
