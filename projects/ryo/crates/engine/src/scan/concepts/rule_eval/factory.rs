//! Bind the file provider and operator buffers for one node execution.
use super::interface::{NodeFactoryServicePort, NodeWorkerServicePort, RuleEvalServicePort};
use super::service::{NodeExecutionService, RuleEvalService};
use super::types::{LentFile, NodeEvalContext};
use crate::answers::types::AnswerPlace;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;

use crate::answers::interface::AnswersServicePort;
use crate::completeness::interface::CompletenessServicePort;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::run::interface::RunServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};

use ryo_table::table::types::{ByteSpan, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;

/// Select publication, coverage, operator vocabulary, file inputs and the worker recorder.
pub fn new<S: Tables, I: Instruments>(
    answers: impl AnswersServicePort,
    classifier: impl CompletenessServicePort + Send + Sync,
    operators: impl OperatorCatalog + Send + Sync,
    words: impl FileInputsServicePort + Send + Sync,
    instruments: I,
) -> impl NodeFactoryServicePort<S, I> + Send + Sync {
    RuleEvalService::new(answers, classifier, operators, words, instruments)
}

impl<Answers, Policy, Op, S, I, W: FileInputsServicePort> NodeFactoryServicePort<S, I>
    for RuleEvalService<Answers, Policy, Op, I, W>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    I: Instruments,
{
    type Classifier = Policy;
    type Publisher = Answers;
    fn publisher(&self) -> &Answers {
        &self.answers
    }
    fn classifier(&self) -> &Policy {
        &self.classifier
    }
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.catalog_words
            .relations()
            .dictionaries()
            .find(words, key)
    }
    /// Iterate direct and embedded children with this worker’s selected lookup.
    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.catalog_words.lookup().child_rows(tree, parent)
    }
    type Worker<'a, 'f, F, Loc, Exec: RunServicePort<S> + 'a>
        = NodeExecutionService<'a, 'f, Answers, Policy, Op, S, F, Loc, I, W, Exec>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}

impl<
    'a,
    'f,
    Answers,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    W: FileInputsServicePort,
    Exec: RunServicePort<S>,
> NodeWorkerServicePort<'a, 'f, RuleEvalService<Answers, Policy, Op, I, W>, S, F, Loc, I, Exec>
    for NodeExecutionService<'a, 'f, Answers, Policy, Op, S, F, Loc, I, W, Exec>
{
    fn new(
        factory: &'a RuleEvalService<Answers, Policy, Op, I, W>,
        ctx: &'a NodeEvalContext<'a, S>,
        worker_group: &'a mut GroupWorkerState<S, Exec>,
        lent: &'a mut Option<LentFile<'f, F>>,
        locate: &'a mut Loc,
    ) -> Self {
        Self {
            eval: factory,
            ctx,
            worker_group,
            lent,
            locate,
        }
    }
}
