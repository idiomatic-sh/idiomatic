// Compile probes of application/screen: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use ryo_language::{ByteSlice, LanguageNumber, SourcePath};
use ryo_measure::InstrumentsOff;
use ryo_operators::{
    BoundComparison, Compare, CompareService, OperatorFault, PlanNodeId, PredicateOutcome,
    PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{BindingNumber, Crossing, CrossingBound, NodeDemand, RuleCut};
use ryo_programs::{Admission, BoundPrograms, HostFiles, Programs};
use ryo_relations::{
    Catalog, CatalogService, Class, Description, DescriptionService, Relation, TreeReading,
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
use ryo_symbols::{Lookup, TextBytes, TextId};
use ryo_table::{
    ByteSpan, CellWord, ColumnNumber, ColumnRead, Position, RowNumber, TableRead, Tables,
};
use ryo_tree::{FileTree, KindsPresent, TreeRead};

/// What execute's per-file view holds to implement `ScreenFile` over a store `S` (finding 1, L47): the filled
/// relations in slots that never move, the worker's word texts, and the cells whose word has no run id with their text
/// (mirrors `let FactSource::Catalog(rel) = source else { return None };`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:243).
struct WorkerFile<'w, S: Tables> {
    /// The worker's store, which lends each filled relation in place.
    store: &'w S,
    /// The file's tree.
    tree: &'w FileTree,
    /// The file's bytes.
    source: &'w [u8],
    /// The file's path.
    path: &'w str,
    /// One word per tree position.
    words: &'w [TextId],
    /// The worker's dictionary texts, indexed by `TextId`.
    dictionary: &'w ryo_symbols::Dictionary,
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
    fill: &'w dyn Fn(Relation) -> Option<S::Table>,
    /// The cells whose word has no number in the worker's dictionary, with their text.
    unnumbered: HashMap<CellWord, Box<[u8]>>,
}

/// Finding 1 and L47 (proof): the fixture exercises first-fill and word routing; `text` reads the worker's dictionary and
/// `any_word` hands an unnumbered cell as its text (mirrors `None => pattern.is_match(subject),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:251).
impl<'w, S: Tables> ScreenFile for WorkerFile<'w, S> {
    type Tree = FileTree;
    type Reader<'r>
        = S::Reader<'r>
    where
        Self: 'r;
    fn tree(&self) -> &FileTree {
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
        match self
            .filled
            .get(&relation)
            .and_then(|slot| slot.get())
            .and_then(Option::as_ref)
        {
            Some(table) if usize::from(self.store.read(table).rows()) == 0 => RowsKnown::NoRows,
            Some(_) => RowsKnown::Rows,
            None => RowsKnown::Unknown,
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        match self.filled.get(&relation).and_then(|slot| {
            slot.get_or_init(|| {
                self.fills.set(self.fills.get() + 1);
                (self.fill)(relation)
            })
            .as_ref()
        }) {
            Some(table) => Facts::Rows(self.store.read(table)),
            None => Facts::Unknown,
        }
    }
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        let Some(table) = self
            .filled
            .get(&relation)
            .and_then(|s| s.get())
            .and_then(Option::as_ref)
        else {
            return WordScan::Unknown;
        };
        let reader = self.store.read(table);
        let cursor = reader.column(column);
        for index in 0..usize::from(reader.rows()) {
            let Ok(row) = u32::try_from(index) else {
                return WordScan::Unknown;
            };
            let cell = cursor.at(RowNumber::from(row));
            let word = match self.unnumbered.get(&cell) {
                Some(text) => ScreenWord::Text(TextBytes::from(text.as_ref())),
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
    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.dictionary.text(id)
    }
    fn field_words(&self) -> &[CellWord] {
        self.fields
    }
    fn find(&self, spelling: TextBytes<'_>) -> ryo_symbols::TextLookup {
        self.dictionary.find(spelling)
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
                            let result = pattern.holds(file.text(id));
                            *slot = Some((s, p, id, result));
                            result
                        }
                    }
                }
                _ => pattern.holds(file.text(id)),
            },
        };
        match outcome {
            PredicateOutcome::Holds => WordMatch::Matches,
            PredicateOutcome::Fails => WordMatch::Misses,
        }
    })
}

/// A distinct prepared comparison shared across calls (regexes.rs:83,109).
#[derive(Clone, PartialEq, Eq, Hash)]
enum PatternKey {
    /// Preserve the complete list when compiling a glob disjunction.
    Globs(Vec<ryo_operators::LiteralText>),
    /// Keep regex bytes distinct from the glob keys.
    Regex(Box<[u8]>),
}

/// Each key publishes one compiled result without holding the map lock during initialization.
type Slot = Arc<OnceLock<Result<BoundComparison, OperatorFault>>>;
#[derive(Default)]
struct PatternMemo {
    /// Entries shared across successive preparations.
    slots: Mutex<HashMap<PatternKey, Slot>>,
}
impl PatternMemo {
    /// Initialize the list once outside the directory lock; two owners can initialize independent lists.
    fn bind<C: Compare>(&self, compare: &C, key: PatternKey) -> Slot {
        let entry = self
            .slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.clone())
            .or_default()
            .clone();
        entry.get_or_init(|| match &key {
            PatternKey::Globs(patterns) => compare.bind_globs(patterns),
            PatternKey::Regex(bytes) => compare.bind(
                ryo_operators::Function::Matches,
                TextBytes::from(bytes.as_ref()),
            ),
        });
        entry
    }
}

/// After the literal gate, a bind refusal keeps both polarities possible (pair_checks.rs:503).
fn may_match(result: Option<&BoundComparison>, text: TextBytes<'_>, positive: bool) -> bool {
    result.is_none_or(|test| (test.holds(text) == PredicateOutcome::Holds) == positive)
}

/// The InvalidPattern guard simplifies to ANY on failure and EMPTY on success (compact.rs:42-49).
#[derive(PartialEq, Debug)]
enum InvalidPatternGuard {
    /// Every file may reach the invalid case; the dependent certificate is unusable.
    Any,
    /// No file reaches the invalid case.
    Empty,
}

fn invalid_guard(comparison: Option<&BoundComparison>) -> InvalidPatternGuard {
    match comparison {
        Some(_) => InvalidPatternGuard::Empty,
        None => InvalidPatternGuard::Any,
    }
}

/// Success shares the memo slot. A refused list keeps either polarity possible and blocks an exact proof.
fn pattern_cases<C: Compare>(
    memo: &PatternMemo,
    compare: &C,
    list: &[ryo_operators::LiteralText],
    text: TextBytes<'_>,
) {
    let first = memo.bind(compare, PatternKey::Globs(list.to_vec()));
    let second = memo.bind(compare, PatternKey::Globs(list.to_vec()));
    assert!(Arc::ptr_eq(&first, &second));
    let valid = first.get().and_then(|r| r.as_ref().ok());
    if valid.is_none() {
        assert!(may_match(valid, text, true) && may_match(valid, text, false));
        assert_eq!(invalid_guard(valid), InvalidPatternGuard::Any);
    } else {
        assert_eq!(invalid_guard(valid), InvalidPatternGuard::Empty);
    }
}

/// The target a rule's file requirements are kept for: a language, or the files no language claims.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RequirementTarget {
    /// One language's files.
    Claimed(LanguageNumber),
    /// The files no language claims.
    Unclaimed,
}

/// One rule's file requirements (build 139's `Requirements`, the content clauses), shared by every worker.
struct RuleRequirements {
    /// The clause words, as text, before the call owner binds them.
    clauses: Vec<Box<[u8]>>,
}

/// The requirement cache `ScreenRequirements` holds: one per loaded `Programs`, with an independent lock for each program.
#[derive(Default)]
struct RequirementCache {
    /// Each rule's requirements made so far, by rule and target.
    held: Vec<Mutex<Vec<(RequirementTarget, Arc<RuleRequirements>)>>>,
}

impl RequirementCache {
    /// R-SCR-1, decision 9: a rule's requirements are made once per rule and language for the loaded rules and shared
    /// by every worker; the answer says whether this call made them (mirrors
    /// `let mut held = self.requirements.lock().unwrap_or_else(std::sync::PoisonError::into_inner);`
    /// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:135).
    fn find_or_make(
        &self,
        rule: usize,
        target: RequirementTarget,
        make: impl FnOnce() -> RuleRequirements,
    ) -> (Arc<RuleRequirements>, bool) {
        let mut held = self.held[rule]
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, found)) = held.iter().find(|(t, _)| *t == target) {
            return (Arc::clone(found), false);
        }
        let made = Arc::new(make());
        held.push((target, Arc::clone(&made)));
        (made, true)
    }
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
    shared::<PatternMemo>();
    shared::<ScreenRequirements>();
    shared::<RequirementCache>();
    sent::<ScreenScratch>();
}

/// The concrete environment used at the edge (pairs.rs:78-113).
struct Env;
impl PrepareScreensEnv for Env {
    type Price = PriceService<InstrumentsOff>;
    type Compare = CompareService<InstrumentsOff>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Instruments = InstrumentsOff;
}

/// Exercise the five factory inputs; the result must implement the preparation interface.
fn composed() -> impl PrepareScreensUseCase {
    PrepareScreensUseCaseImpl::<Env>::new(
        PriceService::new(InstrumentsOff::new()),
        CompareService::new(InstrumentsOff::new()),
        CatalogService::default(),
        DescriptionService::default(),
        InstrumentsOff::new(),
    )
}

/// Finding 4, L47, L72: a cut rule's roots are its crossing steps in the rule's own numbering, mapped to the call's
/// merged plan through `BoundPrograms::node`; a rule with no cut is rooted at its emit (mirrors
/// `Some(cut) => cut.inputs.clone(),` @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:419).
fn target_nodes(
    programs: &Programs,
    bound: &BoundPrograms,
    rule: RuleOrdinal,
    out: &mut Vec<PlanNodeId>,
) {
    for &binding in bound.bindings(rule) {
        if bound.reads(binding).is_err() {
            continue;
        }
        match programs.cut(rule) {
            RuleCut::Split(cut) => out.extend(
                cut.crossing
                    .iter()
                    .map(|crossing| bound.node(binding, crossing.step)),
            ),
            RuleCut::FileLocal | RuleCut::ProjectOnly => out.push(bound.emit(binding).node),
        }
    }
}

/// The file-local steps a node demand reads (mirrors `Self::Column { step, .. } => out.push(*step),`
/// @2a207464c:crates/ryo/crates/executor/src/finish/session/demand.rs:174).
fn demand_steps(demand: &NodeDemand, out: &mut Vec<StepNumber>) {
    match demand {
        NodeDemand::Column { step, .. } => out.push(*step),
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => {
            demand_steps(inner, out);
        }
        NodeDemand::Union(parts) => parts.iter().for_each(|part| demand_steps(part, out)),
    }
}

/// Finding 4 (`domain_steps`): a crossing input whose rows come from exactly one file-local step, read from plan's
/// `Crossing.bound` where build 139 read `Partition.domains` or `reach` (mirrors
/// `let nodes = c.domains.get(n).map(|(_, nodes)| nodes).or_else(|| c.reach.get(n))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:410).
fn domain_step(crossing: &Crossing, steps: &mut Vec<StepNumber>) -> usize {
    steps.clear();
    match &crossing.bound {
        CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => {
            demand_steps(nodes, steps)
        }
        CrossingBound::All | CrossingBound::BelowAncestorDomain(_) => {}
    }
    steps.sort_unstable();
    steps.dedup();
    steps.len()
}

/// Finding 8, L13: a node's own byte span is `TreeRead::span_of` (mirrors
/// `pub fn span_bytes(table: &crate::languages::NodeTable, i: usize) -> std::ops::Range<usize> {`
/// @2a207464c:crates/ryo/crates/executor/src/first.rs:48).
fn span_bytes<T: TreeRead>(tree: &T, at: Position) -> ByteSpan {
    tree.span_of(at)
}

/// N9, L60: injected relation services answer both preparation questions (mirrors
/// `|| relations::service::class_of(rel) == relations::types::Class::Engine`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:87).
fn engine_class(
    catalog: &impl Catalog,
    description: &impl Description,
    relation: Relation,
) -> (Class, TreeReading) {
    (
        description.class_of(relation),
        catalog.tree_reading(relation),
    )
}

/// L11 (proof): the kind walk reads the kinds present in the file (mirrors
/// `for (group, kinds) in node_table::kinds_present(tree).0.iter().enumerate() {`
/// @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:390).
fn kinds_seen(kinds: &KindsPresent) -> usize {
    kinds.kinds().count()
}

/// L17 (proof): an id at or above the dictionary's count answers the empty text, so the regex tests over Symbol cells
/// need no guard (mirrors `return apply(&mut |id| regex.is_match(&symbols[id as usize]));`
/// @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:99).
fn text_past_the_end<L: Lookup>(words: &L) -> usize {
    let bytes: &[u8] = words.text(TextId::from(u32::MAX)).into();
    assert!(bytes.is_empty());
    bytes.len()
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

/// L72 (proof): the admission carries whether a host table is keyed by file, and a default preparation has no input demands in its
/// program (mirrors `let numbered_host = hosted.iter().any(has_files);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:165).
fn admission_files(admission: &Admission) -> HostFiles {
    assert!(PreparedProgram::default().demands().is_empty());
    admission.file_cells
}

/// L47 (proof): the screen reads a word's text through the file port (mirrors
/// `return apply(&mut |id| regex.is_match(&symbols[id as usize]));`
/// @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:102).
fn word_length<F: ScreenFile>(file: &F, word: TextId) -> usize {
    <&[u8]>::from(file.text(word)).len()
}

/// M3.48, check_session.rs:965. Count the maker's insertion and preserve the same cached value on reuse.
fn requirement_count() {
    let cache = RequirementCache {
        held: vec![Mutex::default()],
    };
    let mut total = 0;
    let make = || RuleRequirements {
        clauses: Vec::new(),
    };
    let (first, inserted) = cache.find_or_make(0, RequirementTarget::Unclaimed, make);
    total += usize::from(inserted);
    let (second, inserted) = cache.find_or_make(0, RequirementTarget::Unclaimed, make);
    total += usize::from(inserted);
    assert_eq!(total, 1);
    assert!(Arc::ptr_eq(&first, &second));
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

/// M1.34, check_session.rs:1136. Execute can implement the file lend from either actual PlanInputs vocabulary.
fn active_fields<S: Tables, P: ryo_operators::PlanInputs<S>>(inputs: &P) -> &[CellWord] {
    match inputs.field_words() {
        ryo_operators::FieldWords::Fixed(words) | ryo_operators::FieldWords::File(words) => words,
    }
}

/// M1.31, pair_summary.rs:1347-1442. Typed operator payloads lend all three witness compiler inputs.
fn payloads<'a>(
    items: &'a ryo_operators::SharedItems,
    expr: &'a ryo_operators::SharedExpression,
    rows: &'a ryo_operators::SharedRows,
) -> (
    &'a [ryo_operators::SelectItem],
    &'a ryo_operators::PlanExpression,
    &'a ryo_operators::RowsArguments,
) {
    (items.items(), expr.expression(), rows.arguments())
}

/// M1.37, pair_summary.rs:1389-1442. Preserve operand roles when following either union or antijoin.
fn witness_inputs(plan: &PreparedProgram, node: PlanNodeId) -> Option<(StepNumber, StepNumber)> {
    match plan.call(node) {
        ryo_operators::OperatorCall::Union(args) => Some((args.left, args.right)),
        ryo_operators::OperatorCall::Antijoin(args) => Some((args.left, args.right)),
        _ => None,
    }
}

/// M1.38, check_session/shared.rs:43-52. The step map survives the callback and addresses a binding.
fn mapped_step<L: ryo_plan::Lower>(
    lower: &L,
    plan: &ryo_plan::Plan,
    bindings: &[ryo_plan::WorkerRule],
    binding: BindingNumber,
    step: StepNumber,
) -> PlanNodeId {
    let owned = lower.logical(plan, bindings, |_, slots| slots);
    owned.node(binding, step)
}

/// M1.6-8. Named values on the file, tree and operator interfaces round-trip through their specified representations.
fn word_and_position(raw: u32) -> (u32, u32, u32) {
    (
        u32::from(ryo_table::Half::from(raw)),
        u32::from(TextId::from(raw)),
        u32::from(PlanNodeId::from(raw)),
    )
}

/// M1.3. The recording kit observes the screen point and its matching leave.
fn point_pair() {
    use ryo_measure::Instruments;
    use ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
    let kit = RecordingInstruments::new();
    let point = ryo_measure::PointName::literal(b"screen.prepare_screens");
    let start = kit.enter(point);
    kit.leave(start, 0_u64.into(), 0_u64.into());
    ryo_measure::reports_every_point(&kit.events(), &[point]);
}

/// Finding 15, pairs.rs:376-392. Both prepared columns and scratch positions remain borrowed by the iterator.
fn locations<'a>(
    screens: &'a Screens,
    scratch: &'a ScreenScratch,
    binding: BindingNumber,
) -> impl Iterator<Item = ryo_screen::LocatedNodes<'a>> {
    scratch.located(screens, binding)
}

/// Finding 7, pair_checks.rs:620. Reserved spelling and ordinary literal identity have distinct lookup routes.
fn reserved_identity<W: Intern>(words: &mut W, spelling: TextBytes<'_>) {
    let reserved = words.reserve(spelling);
    assert_eq!(words.text(reserved), spelling);
    assert_ne!(
        words.find(spelling),
        ryo_symbols::TextLookup::Found(reserved)
    );
    let ordinary = words.intern(spelling);
    assert_eq!(
        words.find(spelling),
        ryo_symbols::TextLookup::Found(ordinary)
    );
    assert_ne!(ordinary, reserved);
}

/// Finding 18, pairs.rs:281-297. Read one initially empty slot twice; both readers coexist across the second fill ask.
fn first_fill<S: Tables>(file: &WorkerFile<'_, S>, relation: Relation) {
    assert!(
        file.filled
            .get(&relation)
            .is_some_and(|slot| slot.get().is_none())
    );
    let before = file.fills.get();
    let Facts::Rows(first) = file.facts(relation) else {
        panic!("fixture supplies this relation")
    };
    let Facts::Rows(second) = file.facts(relation) else {
        panic!("second ask must return the filled reader")
    };
    assert_eq!(first.rows(), second.rows());
    assert_eq!(file.fills.get() - before, 1);
}

/// A regex compiled in one preparation is available to the next one (regexes.rs:109-117).
fn regex_reuse<C: Compare>(
    memo: &PatternMemo,
    compare: &C,
    pattern: &[u8],
    subject: TextBytes<'_>,
) -> bool {
    let first = memo.bind(compare, PatternKey::Regex(pattern.into()));
    let reused = memo.bind(compare, PatternKey::Regex(pattern.into()));
    assert!(Arc::ptr_eq(&first, &reused));
    may_match(reused.get().and_then(|r| r.as_ref().ok()), subject, true)
}
