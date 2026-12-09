//! Real `RunService` screen-off vs screen-on span evaluator and `ParityFile` double.

use super::fixtures::{KINDS, ParityEnv};
use crate::screen::interface::{Screen as _, ScreenFile};
use crate::screen::service::ScreenService;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenScratch, ScreenWord, Screens, Verdict, WordMatch, WordScan,
};
use instrumentation::Off;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{
    BoundObservationPlace, CapturePath, CompareService, Demand, FactRows, FieldWords, FileBuffers,
    FrontierPlace, HeldRows, HostedNumber, InputNumber, KernelsService, NativeExtent, NodeRows,
    OpenFileBytes, OperatorFault, PlanInputs, RelationInput, RenderOutcome, RenderRequest,
    RenderRows, Resources, Run as _, RunPhase, RunService, StopsService, TextCarriage,
    WithheldInput,
};
use ryo_plan::BindingNumber;
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{Cells as _, CellsService, Relation, Value};
use ryo_store::{ColumnPoolService, Store, Stores, WorkerTable};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, Offset, RowCount, RowNumber, StoredRead,
    TableColumns, WorkerShare,
};
use ryo_tree::{FileTree, KindBits, NO_FIELD, TreeRead as _, TreeWrite as _};
use std::collections::BTreeSet;

type ParityStore = Store<ColumnPoolService<Off>, Off>;
type ParityTable = WorkerTable<ColumnPoolService<Off>, Off>;

#[derive(Clone, Copy)]
pub(super) struct NoReader;
#[derive(Clone, Copy)]
pub(super) struct NoCursor;
impl ColumnRead for NoCursor {
    fn at(&self, _: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl StoredRead for NoReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl TableColumns for NoReader {
    type Cursor<'c> = NoCursor;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        NoCursor
    }
}

pub(super) struct ParityFile {
    pub tree: FileTree,
    pub source: Vec<u8>,
    pub words: Vec<TextId>,
    pub dict: Dictionary,
    pub complete: Completeness,
    pub parse: ParseRecovery,
    pub unknown_facts: bool,
}

impl ParityFile {
    pub(super) fn new(programs: &Programs, source: &[u8], tokens: &[(u16, u32, u32)]) -> Self {
        let mut dict = ryo_symbols::intern::service::layer(ryo_programs::symbols(programs));
        let mut tree = FileTree::default();
        {
            let mut w =
                ryo_tree::tree_write::service::writer(&mut tree, Count::from(tokens.len() + 1));
            w.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
            for &(kind, start, end) in tokens {
                w.token(
                    KindBits::from(kind),
                    NO_FIELD,
                    Offset::from(start),
                    Offset::from(end),
                );
            }
            w.leave_node(Offset::from(u32::try_from(source.len()).unwrap_or(0_u32)));
        }
        let mut words = vec![dict.intern(TextBytes::from(b"".as_slice()))];
        for &(_, start, end) in tokens {
            let slice = source
                .get(usize::try_from(start).unwrap_or(0)..usize::try_from(end).unwrap_or(0))
                .unwrap_or_default();
            words.push(dict.intern(TextBytes::from(slice)));
        }
        Self {
            tree,
            source: source.to_vec(),
            words,
            dict,
            complete: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            parse: ParseRecovery::Whole,
            unknown_facts: false,
        }
    }
}

impl ScreenFile for ParityFile {
    type Tree = FileTree;
    type Reader<'r> = NoReader;
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(self.source.as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/parity.ext")
    }
    fn parse(&self) -> ParseRecovery {
        self.parse
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::Projected(&self.words)
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> &[Relation] {
        &[]
    }
    fn rows_known(&self, _: Relation) -> RowsKnown {
        if self.unknown_facts {
            RowsKnown::Unknown
        } else {
            RowsKnown::NoRows
        }
    }
    fn facts(&self, _: Relation) -> Facts<Self::Reader<'_>> {
        if self.unknown_facts {
            Facts::Unknown
        } else {
            Facts::Rows(NoReader)
        }
    }
    fn any_word(
        &self,
        _: Relation,
        _: ColumnNumber,
        _: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        WordScan::Unknown
    }
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        test(self.dict.text(word))
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.dict.find(spelling)
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

struct EvalInputs<'a> {
    tree: &'a FileTree,
    kind_words: &'a [CellWord],
    text_kinds: Vec<TextCarriage>,
}
impl PlanInputs<ParityStore> for EvalInputs<'_> {
    type Tree = FileTree;
    fn facts(&self, _: RelationInput) -> FactRows<ParityTable> {
        FactRows::Refused(OperatorFault::NotRun)
    }
    fn fill(
        &mut self,
        _: RelationInput,
        _: &Demand,
        _: &mut FileBuffers<ParityStore>,
        _: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn frontier(&self, _: FrontierPlace) -> HeldRows<ParityTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn hosted(&self, _: HostedNumber) -> HeldRows<ParityTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn supplied(&self, _: InputNumber) -> HeldRows<ParityTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn observation(&self, _: BoundObservationPlace) -> HeldRows<ParityTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn tree(&self) -> &Self::Tree {
        self.tree
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(1_u64))
    }
    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }
    fn native_extent(&self, _: RelationInput) -> NativeExtent {
        NativeExtent::Own
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        &self.text_kinds
    }
}

struct NoRender;
impl RenderRows for NoRender {
    fn render<'a>(
        &mut self,
        _: impl Iterator<Item = RenderRequest<'a>>,
        _: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

struct EvalResources<'a> {
    source: &'a [u8],
    absent: TextId,
    dict: Dictionary,
}
impl Resources for EvalResources<'_> {
    type Render<'a>
        = NoRender
    where
        Self: 'a;
    fn path(&self, _: CellWord) -> TextBytes<'_> {
        TextBytes::from(b"src/parity.ext".as_slice())
    }
    fn capture_path(&self, _: CellWord) -> Result<CapturePath, OperatorFault> {
        Err(OperatorFault::NotRun)
    }
    fn absent_word(&self) -> TextId {
        self.absent
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        NoRender
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(self.source)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dict
    }
}

pub(super) fn eval_spans_screen_off(
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile,
    kind_words: &[CellWord],
) -> BTreeSet<(u32, u32)> {
    let plan = ryo_programs::bound_plan(bound);
    let emit = ryo_programs::bound_emit(bound, binding);
    let runner = RunService::new(
        KernelsService::new(CompareService::new(Off), Off),
        StopsService::new(Off),
        Off,
    );
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut inputs = EvalInputs {
        tree: &file.tree,
        kind_words,
        text_kinds: vec![TextCarriage::Carries; KINDS.len()],
    };
    let mut resources = EvalResources {
        source: &file.source,
        absent: ryo_programs::absent_word(programs),
        dict: ryo_symbols::intern::service::layer(ryo_programs::symbols(programs)),
    };
    runner
        .run(plan, emit.node, &mut buffers, &mut inputs, &mut resources)
        .expect("evaluate rule");
    let NodeRows::Materialized(reader) = ryo_operators::run::service::rows(&buffers, emit.node)
    else {
        return BTreeSet::new();
    };
    let span_col = emit.key.first().copied().expect("span key column");
    let mut spans = BTreeSet::new();
    for row in 0_usize..usize::from(reader.rows()) {
        let word = reader.cell(RowNumber::from(u32::try_from(row).unwrap_or(0)), span_col);
        if let Value::Span(span) = CellsService.decode(CellKind::Span, word) {
            let _ins = spans.insert((u32::from(span.start), u32::from(span.end)));
        }
    }
    spans
}

pub(super) fn eval_spans_screen_on(
    service: &ScreenService<ParityEnv>,
    screens: &Screens,
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile,
    kind_words: &[CellWord],
) -> (Verdict, BTreeSet<(u32, u32)>) {
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(screens, &[binding], file, &mut scratch, &mut verdicts);
    service.checks(screens, &[binding], file, &mut scratch, &mut verdicts);
    let spans = match verdicts[0] {
        Verdict::Skip | Verdict::DeferredEmpty => BTreeSet::new(),
        Verdict::ExactCandidate => {
            let mut set = BTreeSet::new();
            for loc in scratch.located(screens, binding) {
                for pos in loc.nodes.iter() {
                    let span = file.tree.span_of(pos);
                    let _ins = set.insert((u32::from(span.start), u32::from(span.end)));
                }
            }
            set
        }
        Verdict::Run | Verdict::Absent => {
            eval_spans_screen_off(programs, bound, binding, file, kind_words)
        }
    };
    (verdicts[0], spans)
}
