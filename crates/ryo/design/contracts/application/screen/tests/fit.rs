// Compile probes of application/screen: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{
    BoundComparison, Compare, OperatorFault, PredicateOutcome,
    RuleOrdinal,
};
use ryo_plan::BindingNumber;
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Class, Description, Relation, TreeReading,
};
use ryo_screen::domain::price::service::PriceService;
use ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase;
use ryo_screen::inbound::use_cases::prepare_screens::use_case::{
    PrepareScreensEnv, PrepareScreensUseCaseImpl,
};
use ryo_screen::{
    Completeness, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown, ScreenFile,
    ScreenLanguage, ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens,
    WordMatch, WordScan,
};
use ryo_symbols::Intern;
use ryo_symbols::{TextBytes, TextId};
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead, RowNumber, StoredRead, TableColumns,
    Tables,
};
use ryo_tree::TreeRead;

/// What execute's per-file view holds to implement `ScreenFile` over a store `S` (finding 1, L47): the filled
/// relations in slots that never move, the worker's word texts, and the cells whose word has no run id with their text
/// (mirrors `let FactSource::Catalog(rel) = source else { return None };`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:243).
struct WorkerFile<'w, S: Tables, T: TreeRead, W: Intern> {
    /// The worker's store, which lends each filled relation in place.
    store: &'w std::cell::RefCell<ryo_operators::FileBuffers<S>>,
    /// The file's tree.
    tree: &'w T,
    /// The file's bytes.
    source: &'w [u8],
    /// The file's path.
    path: &'w str,
    /// One word per tree position.
    words: &'w [TextId],
    /// The worker's dictionary texts, indexed by `TextId`.
    dictionary: &'w std::cell::RefCell<W>,
    /// Code-indexed field vocabulary for the active file.
    fields: &'w [CellWord],
    /// Actual installed projections requiring a domain.
    projected: &'w [(BindingNumber, ryo_operators::FrontierPlace)],
    /// The relations read in part in this file.
    partial: Vec<Relation>,
    /// Whether the language read the file whole or recovered its tree from syntax errors.
    parse: ParseRecovery,
    /// The filled relations, one slot each, set once.
    filled: HashMap<Relation, std::cell::OnceCell<Option<S::Table>>>,
    /// Counts actual first fills behind facts.
    fills: std::cell::Cell<usize>,
    /// The worker's first-fill operation for a relation.
    fill: &'w dyn Fn(
        Relation,
        &mut ryo_operators::FileBuffers<S>,
        &mut W,
    ) -> Option<S::Table>,
    /// The cells whose word has no number in the worker's dictionary, with their text.
    unnumbered: HashMap<CellWord, Box<[u8]>>,
}

/// Finding 1 and L47 (proof): the fixture exercises first-fill and word routing; `text` reads the worker's dictionary and
/// `any_word` hands an unnumbered cell as its text (mirrors `None => pattern.is_match(subject),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:251).
impl<'w, S: Tables, T: TreeRead, W: Intern> ScreenFile for WorkerFile<'w, S, T, W> {
    type Tree = T;
    type Reader<'r>
        = S::Reader<'r>
    where
        Self: 'r;
    fn tree(&self) -> &T {
        self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        self.source.into()
    }
    fn path(&self) -> SourcePath<'_> {
        self.path.into()
    }
    fn parse(&self) -> ParseRecovery {
        self.parse
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::Projected(self.words)
    }
    fn complete(&self) -> Completeness {
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Partial,
        }
    }
    fn read_in_part(&self) -> &[Relation] {
        &self.partial
    }
    fn rows_known(&self, relation: Relation) -> RowsKnown {
        if self.partial.contains(&relation) {
            return RowsKnown::Unknown;
        }
        match self
            .filled
            .get(&relation)
            .and_then(|slot| slot.get())
            .and_then(Option::as_ref)
        {
            Some(table) if usize::from(self.store.borrow_mut().read(table).rows()) == 0 => {
                RowsKnown::NoRows
            }
            Some(_) => RowsKnown::Rows,
            None => RowsKnown::Unknown,
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        if self.partial.contains(&relation) {
            return Facts::Unknown;
        }
        match self.filled.get(&relation).and_then(|slot| {
            slot.get_or_init(|| {
                self.fills.set(self.fills.get() + 1);
                (self.fill)(
                    relation,
                    &mut self.store.borrow_mut(),
                    &mut self.dictionary.borrow_mut(),
                )
            })
            .as_ref()
        }) {
            Some(table) => Facts::Rows(self.store.borrow_mut().read(table)),
            None => Facts::Unknown,
        }
    }
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        if self.partial.contains(&relation) {
            return WordScan::Unknown;
        }
        let Some(table) = self
            .filled
            .get(&relation)
            .and_then(|s| s.get())
            .and_then(Option::as_ref)
        else {
            return WordScan::Unknown;
        };
        let reader = self.store.borrow_mut().read(table);
        let cursor = reader.column(column);
        for index in 0..usize::from(reader.rows()) {
            let Ok(row) = u32::try_from(index) else {
                return WordScan::Unknown;
            };
            let cell = cursor.at(RowNumber::from(row));
            let word = match self.unnumbered.get(&cell) {
                Some(bytes) => {
                    let text = TextBytes::from(bytes.as_ref());
                    match self.find(text) {
                        ryo_symbols::TextLookup::Found(id) => ScreenWord::Known(id),
                        ryo_symbols::TextLookup::Missing => ScreenWord::Text(text),
                    }
                }
                None => match u32::try_from(u64::from(cell)) {
                    Ok(raw) => ScreenWord::Known(TextId::from(raw)),
                    Err(_) => return WordScan::Unknown,
                },
            };
            if test(word) == WordMatch::Matches {
                return WordScan::Matched;
            }
        }
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        id: TextId,
        test: impl for<'a> FnOnce(TextBytes<'a>) -> WordMatch,
    ) -> WordMatch {
        test(self.dictionary.borrow().text(id))
    }
    fn field_words(&self) -> &[CellWord] {
        self.fields
    }
    fn find(&self, spelling: TextBytes<'_>) -> ryo_symbols::TextLookup {
        self.dictionary.borrow().find(spelling)
    }
    fn projection_domain(
        &self,
        binding: BindingNumber,
        place: ryo_operators::FrontierPlace,
    ) -> ryo_screen::DomainDemand {
        if self
            .projected
            .iter()
            .any(|(b, p)| *b == binding && p.rule == place.rule && p.input == place.input)
        {
            ryo_screen::DomainDemand::Needed
        } else {
            ryo_screen::DomainDemand::Unneeded
        }
    }
}

/// Tagged decisions from pair_checks.rs:95-128; raw cells and unrepresentable scopes bypass the slots.
fn column_matches<F: ScreenFile>(
    file: &F,
    relation: Relation,
    column: ColumnNumber,
    pattern: &BoundComparison,
    scope: usize,
    predicate: usize,
    slots: &mut [Option<(u32, u32, TextId, PredicateOutcome)>; 4096],
) -> WordScan {
    let scoped = |id| match file.test_text(id, |text| match pattern.holds(text) {
        PredicateOutcome::Holds => WordMatch::Matches,
        PredicateOutcome::Fails => WordMatch::Misses,
    }) {
        WordMatch::Matches => PredicateOutcome::Holds,
        WordMatch::Misses => PredicateOutcome::Fails,
    };
    file.any_word(relation, column, |word| {
        let outcome = match word {
            ScreenWord::Text(text) => pattern.holds(text),
            ScreenWord::Known(id) => match (u32::try_from(scope), u32::try_from(predicate)) {
                (Ok(s), Ok(p)) if s != u32::MAX => {
                    let offset =
                        (p.wrapping_mul(0x9e3779b9) ^ s.wrapping_mul(0x85ebca6b) ^ u32::from(id))
                            & 4095;
                    let slot = &mut slots[usize::from(u16::try_from(offset).unwrap_or_default())];
                    match *slot {
                        Some((a, b, c, result)) if (a, b, c) == (s, p, id) => result,
                        _ => {
                            let result = scoped(id);
                            *slot = Some((s, p, id, result));
                            result
                        }
                    }
                }
                _ => scoped(id),
            },
        };
        match outcome {
            PredicateOutcome::Holds => WordMatch::Matches,
            PredicateOutcome::Fails => WordMatch::Misses,
        }
    })
}

/// R-SCR-1 (decision 9): the caller hands the requirement cache kept beside the loaded `Programs`, and a language
/// names itself in `ScreenLanguage.language` (mirrors
/// `let (clauses, computed) = program.requirements(reader_id, || {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:961).
fn prepare_one<P: PrepareScreensUseCase, W: Intern>(
    use_case: &P,
    programs: &Programs,
    requirements: &ScreenRequirements,
    bound: &BoundPrograms,
    admitted: &[RuleOrdinal],
    language: &ScreenLanguage<'_>,
    words: &mut W,
) -> (Screens, Screens) {
    let claimed = use_case.prepare_screens(
        programs,
        requirements,
        bound,
        admitted,
        ScreenTarget::Claimed(language),
        words,
    );
    let unclaimed = use_case.prepare_screens(
        programs,
        requirements,
        bound,
        admitted,
        ScreenTarget::Unclaimed,
        words,
    );
    (claimed, unclaimed)
}

/// Decision 15 (N8): the checks pass runs no witness program on a recovered parse (mirrors
/// `if recovery == ryo_execution_domain::domain::coverage::types::Recovery::Whole`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1280).
fn runs_witnesses<F: ScreenFile>(file: &F) -> bool {
    file.parse() == ParseRecovery::Whole
}

/// Holds a value that crosses threads read-only.
fn shared<T: Send + Sync>() {}

/// Holds a value moved to its worker.
fn sent<T: Send>() {}

/// Finding 3 (L47): the screens with their bound patterns stay `Send + Sync`, and the scratch is `Send` (mirrors
/// `static PREPARED: RefCell<HashMap<(bool, Box<str>), Option<Rc<Matcher>>>> = Default::default();`
/// @2a207464c:crates/ryo/crates/executor/src/pair_summary/regexes.rs:14, which they replace).
fn screens_cross_workers() {
    shared::<Screens>();
    shared::<ScreenRequirements>();
    sent::<ScreenScratch>();
}

/// Factory-local comparison results, consumed in preparation order for both pattern forms.
struct LocalCompare(Mutex<std::collections::VecDeque<Result<BoundComparison, OperatorFault>>>);
impl LocalCompare {
    fn next(&self) -> Result<BoundComparison, OperatorFault> {
        self.0.lock().unwrap().pop_front().expect("one comparison per scripted bind")
    }
}
impl Compare for LocalCompare {
    fn bind(&self, _: ryo_operators::Function, _: TextBytes<'_>) -> Result<BoundComparison, OperatorFault> {
        self.next()
    }
    fn bind_globs(&self, _: &[ryo_operators::LiteralText]) -> Result<BoundComparison, OperatorFault> {
        self.next()
    }
}

/// Empty relation catalog used for the unclaimed target. A column lookup cannot produce a column.
struct LocalCatalog;
impl Catalog for LocalCatalog {
    fn column_name(&self, _: ryo_relations::Column) -> ryo_relations::NameRef<'static> {
        panic!("empty catalog has no such item")
    }
    fn column_named(&self, _: ryo_relations::Relation, _: ryo_relations::NameRef<'_>) -> ryo_relations::ColumnLookup {
        ryo_relations::ColumnLookup::NotAColumn
    }
    fn columns(&self, _: ryo_relations::Relation) -> &'static [ryo_relations::Column] {
        &[]
    }
    fn covers_own_tree_for(&self, _: ryo_relations::Relation, _: ryo_relations::Expansions) -> ryo_relations::TreeCoverage {
        ryo_relations::TreeCoverage::NotOwnTree
    }
    fn effective_extent(&self, extent: ryo_relations::NodeExtent, _: ryo_relations::Expansions) -> ryo_relations::NodeExtent {
        extent
    }
    fn fact_form(&self, _: ryo_relations::Relation) -> ryo_relations::FactForm {
        ryo_relations::FactForm::NodeTable(ryo_relations::NodeExtent::Own)
    }
    fn host_cell_kind(&self, _: ryo_relations::HostKind) -> ryo_table::CellKind {
        ryo_table::CellKind::Number
    }
    fn is_key(&self, _: ryo_relations::Column) -> ryo_relations::ColumnKeyness {
        panic!("empty catalog has no such item")
    }
    fn key_columns(&self, _: ryo_relations::Relation) -> &'static [ryo_relations::Column] {
        &[]
    }
    fn kind(&self, _: ryo_relations::Column) -> ryo_table::CellKind {
        panic!("empty catalog has no such item")
    }
    fn kinds(&self, _: ryo_relations::Relation) -> &'static [ryo_table::CellKind] {
        &[]
    }
    fn name(&self, _: ryo_relations::Relation) -> ryo_relations::NameRef<'static> {
        panic!("empty catalog has no such item")
    }
    fn number_of(&self, _: ryo_relations::Relation) -> ryo_table::Count {
        0_usize.into()
    }
    fn relation_named(&self, _: ryo_relations::NameRef<'_>) -> ryo_relations::RelationLookup {
        ryo_relations::RelationLookup::NotARelation
    }
    fn relation_of(&self, _: ryo_relations::Column) -> ryo_relations::Relation {
        panic!("empty catalog has no such item")
    }
    fn scope_of(&self, _: ryo_relations::Relation) -> ryo_relations::RowScope {
        ryo_relations::RowScope::File
    }
    fn tree_reading(&self, _: ryo_relations::Relation) -> ryo_relations::TreeReading {
        TreeReading::Filled
    }
    fn all(&self) -> &'static [ryo_relations::Relation] {
        &[]
    }
}

/// Relation metadata for the engine-only description case.
struct LocalDescription;
impl Description for LocalDescription {
    fn class_of(&self, _: ryo_relations::Relation) -> ryo_relations::Class {
        Class::Engine
    }
    fn folder_of(&self, _: ryo_relations::Relation) -> ryo_relations::Folder {
        "test".into()
    }
    fn needs_notes(&self, _: ryo_relations::Relation) -> ryo_relations::RelationNotes {
        ryo_relations::RelationNotes::Unneeded
    }
    fn promise_of(&self, _: ryo_relations::Relation) -> ryo_relations::RelationPromise {
        ryo_relations::RelationPromise::Baseline
    }
    fn provenance_of(&self, _: ryo_relations::Relation) -> ryo_relations::Provenance {
        ryo_relations::Provenance::Engine
    }
    fn vocabulary_of(&self, _: ryo_relations::Column) -> ryo_relations::Vocabulary {
        ryo_relations::Vocabulary::Open
    }
}

/// The five factory inputs belong to this probe or to screen itself.
struct Env;
impl PrepareScreensEnv for Env {
    type Price = PriceService<PointLog>;
    type Compare = LocalCompare;
    type Catalog = LocalCatalog;
    type Description = LocalDescription;
    type Instruments = PointLog;
}

/// Prepare an unclaimed empty target and verify that no relation or requirement was scheduled.
fn composed(programs: &Programs, bound: &BoundPrograms, words: &mut impl Intern) {
    let kit = PointLog::default();
    let service = PrepareScreensUseCaseImpl::<Env>::new(
        PriceService::new(kit.clone()), LocalCompare(Mutex::default()), LocalCatalog, LocalDescription, kit,
    );
    let screens = service.prepare_screens(
        programs, &ScreenRequirements::default(), bound, &[], ScreenTarget::Unclaimed, words,
    );
    assert!(screens.asked_first().is_empty());
    assert_eq!(usize::from(screens.requirement_programs()), 0);
}

/// Resolve a field code through the actual file and find a literal through its dictionary (pair_skip.rs:402).
fn file_words<F: ScreenFile>(
    file: &F,
    code: usize,
    literal: TextBytes<'_>,
) -> (Option<CellWord>, ryo_symbols::TextLookup) {
    (file.field_words().get(code).copied(), file.find(literal))
}

/// L69 (proof): one `Presence`, the tree's, named through the screen's re-export (mirrors
/// `let (home, absent) = b.absent.get_or_insert_with(|| (id.0, Vec::new()));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:336).
fn one_presence() -> ryo_screen::Presence {
    ryo_tree::Presence::Present
}

/// L47 (proof): the screen reads a word's text through the file port (mirrors
/// `return apply(&mut |id| regex.is_match(&symbols[id as usize]));`
/// @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:102).
fn word_length<F: ScreenFile>(file: &F, word: TextId) -> usize {
    let mut len = 0;
    file.test_text(word, |text| {
        len = <&[u8]>::from(text).len();
        WordMatch::Matches
    });
    len
}

/// M2.31 and M2.93, pairs.rs:341-344. A shared static origin changes the mask only for a demanded projection.
fn add_dead_origin<F: ScreenFile>(
    file: &F,
    binding: BindingNumber,
    place: ryo_operators::FrontierPlace,
    origin_dead: bool,
    absent: &mut bool,
) {
    *absent |=
        origin_dead && file.projection_domain(binding, place) == ryo_screen::DomainDemand::Needed;
}

/// M2.93, check_session.rs:1179. Execute unions screen projection needs and the binding's own tree reads.
fn tree_needs(
    screens: &Screens,
    bound: &BoundPrograms,
    binding: BindingNumber,
) -> std::collections::BTreeSet<ryo_programs::TreeNeed> {
    let needs: &[ryo_programs::TreeNeed] = screens.tree_needs(binding);
    needs
        .iter()
        .chain(
            bound
                .reads(binding)
                .into_iter()
                .flat_map(|reads| reads.tree.iter()),
        )
        .copied()
        .collect()
}

/// Local event log for observing the preparation service through its injected Instruments.
#[derive(Clone, Default)]
struct PointLog(Arc<Mutex<Vec<PointEvent>>>);

/// Distinguish phase boundaries from outcomes so the tests can count each pass independently.
#[derive(Debug, PartialEq)]
enum PointEvent {
    Enter(instrumentation::PointName),
    Leave(instrumentation::PointName),
    Outcome(instrumentation::PointName, instrumentation::OutcomeName),
}

impl instrumentation::Instruments for PointLog {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().push(PointEvent::Enter(point));
        point
    }
    fn leave(&self, point: Self::Start, _: &[instrumentation::MeasurementCount]) {
        self.0.lock().unwrap().push(PointEvent::Leave(point));
    }
    fn outcome(&self, point: Self::Start, name: instrumentation::OutcomeName) {
        self.0.lock().unwrap().push(PointEvent::Outcome(point, name));
    }
}

/// M1.3. The pricing service enters and leaves its named point around arrangement.
fn point_pair(program: &mut ryo_screen::WitnessProgram) {
    use ryo_screen::domain::price::interface::Price;
    let kit = PointLog::default();
    let point = instrumentation::point_literal(b"screen.prepare.arrange");
    PriceService::new(kit.clone()).arrange(program);
    assert_eq!(*kit.0.lock().unwrap(), [PointEvent::Enter(point), PointEvent::Leave(point)]);
}

/// Finding 15, pairs.rs:376-392. Both prepared columns and scratch positions remain borrowed by the iterator.
fn locations<'a>(
    screens: &'a Screens,
    scratch: &'a ScreenScratch,
    binding: BindingNumber,
) -> impl Iterator<Item = ryo_screen::LocatedNodes<'a>> {
    scratch.located(screens, binding)
}

/// P2.41/42, cost.rs:207. Price real populated programs with an external family schedule and the default service.
struct LocalPrice;
impl ryo_screen::domain::price::interface::Price for LocalPrice {
    fn arrange(&self, program: &mut ryo_screen::WitnessProgram) {
        program.arrange_by(|f| usize::from(f == ryo_screen::WitnessFamily::Fact).into());
        point_pair(program);
    }
}

/// P2.37/38/42, check_session.rs:1280-1310. Delegate both passes and read proof data only for exact candidates.
fn prepared_pass<F: ScreenFile>(
    screens: &Screens,
    binding: BindingNumber,
    file: &F,
    scratch: &mut ScreenScratch,
) -> (usize, usize, usize) {
    let mut verdict = [ryo_screen::Verdict::Run];
    screens.contents(&[binding], file, scratch, &mut verdict);
    screens.checks(&[binding], file, scratch, &mut verdict);
    let nodes = if verdict[0] == ryo_screen::Verdict::ExactCandidate {
        scratch
            .located(screens, binding)
            .map(|emit| emit.nodes.iter().count())
            .sum()
    } else {
        0
    };
    (
        nodes,
        usize::from(scratch.distinct_pairs()),
        usize::from(scratch.literal_positions()),
    )
}

/// P2.41, check_session/pairs.rs:34. A preparation fake can supply an empty prepared set without building an engine.
struct EmptyPrep;
impl PrepareScreensUseCase for EmptyPrep {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut impl Intern,
    ) -> Screens {
        Screens::empty()
    }
}

/// The replacement preparation produces its own empty response independently on every call.
fn independent_preparation(programs: &Programs, bound: &BoundPrograms, words: &mut impl Intern) {
    let screens = EmptyPrep.prepare_screens(
        programs, &ScreenRequirements::default(), bound, &[], ScreenTarget::Unclaimed, words,
    );
    assert!(screens.asked_first().is_empty());
    assert_eq!(usize::from(screens.requirement_programs()), 0);
}

/// A caller can retain the first borrowed file reader across a second relation ask.
fn borrowed_readers<F: ScreenFile>(
    file: &F,
    first: Relation,
    next: Relation,
) -> (Facts<F::Reader<'_>>, Facts<F::Reader<'_>>) {
    let first = file.facts(first);
    let next = file.facts(next);
    (first, next)
}
