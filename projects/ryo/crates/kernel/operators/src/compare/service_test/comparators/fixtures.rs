//! Shared worker fixture for comparator unit tests.
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort as _;
use crate::compare::concepts::scalar_vm::interface::{
    RegisterMachineServicePort as _, ScalarVmServicePort as _,
};
use crate::compare::concepts::scalar_vm::service_test::CellWorker;
use crate::compare::types::SourceColumns;
use crate::kernels::concepts::flat_eval;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;
use crate::observation::interface::ObservationServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;

use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;

use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::schema::ScalarCell;

use crate::compare::types::{AnswerBank, Function, PredicateOutcome, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;

use crate::operator_catalog::errors::OperatorFault;
use crate::render_rows::interface::RenderRowsServicePort;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, DirectSlice, RowNumber};

/// Literal expressions never request a table cursor or a rendered document.
#[derive(Clone, Copy)]
pub(super) enum Unread {}
impl ColumnRead for Unread {
    fn at(&self, _row: RowNumber) -> CellWord {
        match *self {}
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}
impl RenderRowsServicePort for Unread {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(move |_| match *self {})
    }
}
/// A worker that supplies the real symbol spelling for every interned word.
pub(super) struct Worker<Words>(Dictionary, Words);
impl<Words: InternServicePort> Worker<Words> {
    /// Start with the standard reserved IDs and no ordinary words.
    pub(super) fn empty(dictionaries: Words) -> Self {
        Self(
            dictionaries.layer(&FrozenDictionary::default()),
            dictionaries,
        )
    }
}
impl<Words: InternServicePort> FileResourcesServicePort for Worker<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.1.find(&self.0, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.1.intern(&mut self.0, text)
    }
    fn words(&self) -> &Dictionary {
        &self.0
    }

    type Render<'a> = Unread;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        panic!("no path operand")
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        panic!("no captures")
    }
    fn absent_word(&self) -> TextId {
        panic!("no absent-word lookup")
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        panic!("scalar comparison cannot render")
    }
    fn source(&self) -> OpenFileBytes<'_> {
        panic!("scalar comparison cannot read the source file")
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.0
    }
}

/// Bytecode runner for the unit tests, using the configured scalar bindings.
pub(crate) struct PureComparison<B>(pub(crate) B);
impl<B> PureComparison<B>
where
    B: ScalarBindingsServicePort
        + ObservationServicePort
        + ExpressionBindingServicePort
        + GlobCompilerServicePort,
    B::Selection: ScalarSelectionServicePort,
{
    fn run_program<C>(
        &self,
        term: &Scalar,
        columns: &[SourceColumns<C>],
        rows: &[RowNumber],
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead,
    {
        let flat = flat_eval::factory::new(Off);
        let compiler = flat_tests::open_compiler(&flat, columns);
        let code = compiler.compile_value(term);
        CellWorker::from(&self.0)
            .loan(res)
            .row_machine(&mut AnswerBank::default())(columns)
        .execute_program(&code, rows)
    }
    /// Test a prepared predicate against source cursors in unit tests.
    pub(crate) fn selected_pure<C>(
        &self,
        predicate: &Scalar,
        columns: &[SourceColumns<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(PredicateOutcome::from(
            self.run_program(predicate, columns, rows, resources)?,
        ))
    }
    /// Evaluate one output expression into the worker's word domain in unit tests.
    pub(crate) fn projected_pure<C>(
        &self,
        operand: &Scalar,
        columns: &[SourceColumns<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<CellWord, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(self.run_program(operand, columns, rows, resources)?.1)
    }
    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    pub(crate) fn evaluate_dynamic_pattern(
        &self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault> {
        CellWorker::from(&self.0)
            .loan(res)
            .evaluate_dynamic_pattern(function, left, right, answers)
    }
}
