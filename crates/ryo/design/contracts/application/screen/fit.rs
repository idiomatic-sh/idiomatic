// Compile probes of application/screen: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use ryo_language::{ByteSlice, LanguageNumber, SourcePath};
use ryo_measure::InstrumentsOff;
use ryo_operators::{
    BoundComparison, Compare, CompareService, Function, OperatorFault, PlanInputs, PlanNodeId, PredicateOutcome,
    PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{Crossing, CrossingBound, NodeDemand, RuleCut};
use ryo_programs::{Admission, BoundPrograms, HostFiles, Programs};
use ryo_relations::{Catalog, CatalogService, Class, Description, DescriptionService, Relation, TreeReading};
use ryo_screen::domain::price::service::PriceService;
use ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase;
use ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl;
use ryo_screen::{
    Completeness, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown, ScreenFile, ScreenLanguage,
    ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens, WordMatch, WordScan,
};
use ryo_symbols::Intern;
use ryo_symbols::{Lookup, TextBytes, TextId};
use ryo_table::{ByteSpan, CellWord, ColumnNumber, ColumnRead, Position, RowNumber, TableRead, Tables};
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
    texts: &'w [Box<[u8]>],
    /// The relations read in part in this file.
    partial: Vec<Relation>,
    /// Whether the language read the file whole or recovered its tree from syntax errors.
    parse: ParseRecovery,
    /// The filled relations, one slot each, set once.
    filled: HashMap<Relation, S::Table>,
    /// The cells whose word has no number in the worker's dictionary, with their text.
    unnumbered: HashMap<CellWord, Box<[u8]>>,
}

/// Finding 1 and L47 (proof): execute implements `ScreenFile` in safe Rust; `text` reads the worker's dictionary and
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
        ByteSlice(self.source)
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath(self.path)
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
        match self.filled.get(&relation) {
            Some(table) if self.store.read(table).rows().0 == 0 => RowsKnown::NoRows,
            Some(_) => RowsKnown::Rows,
            None => RowsKnown::Unknown,
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        match self.filled.get(&relation) {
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
        let Some(table) = self.filled.get(&relation) else {
            return WordScan::Unknown;
        };
        let reader = self.store.read(table);
        let cursor = reader.column(column);
        let rows = u32::try_from(reader.rows().0).unwrap_or(u32::MAX);
        for row in 0..rows {
            let cell = cursor.at(RowNumber(row));
            let word = match self.unnumbered.get(&cell) {
                Some(text) => ScreenWord::Text(TextBytes(text)),
                None => ScreenWord::Known(TextId(u32::try_from(cell.0).unwrap_or(u32::MAX))),
            };
            if test(word) == WordMatch::Matches {
                return WordScan::Matched;
            }
        }
        WordScan::NoneMatched
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.texts.get(id.0 as usize).map_or(TextBytes(b""), |text| TextBytes(text))
    }
}

/// Finding 1 and finding 7 (L47): the checks pass tests a word column against a bound pattern, keeping each
/// `TextId`'s answer in the worker's scratch across files and testing an unnumbered cell's text directly (mirrors
/// `Some(&id) => test(id),` @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:250).
fn column_matches<F: ScreenFile>(
    file: &F,
    relation: Relation,
    column: ColumnNumber,
    pattern: &BoundComparison,
    answers: &mut HashMap<TextId, PredicateOutcome>,
) -> WordScan {
    file.any_word(relation, column, |word| {
        let outcome = match word {
            ScreenWord::Known(id) => *answers.entry(id).or_insert_with(|| pattern.holds(file.text(id))),
            ScreenWord::Text(text) => pattern.holds(text),
        };
        match outcome {
            PredicateOutcome::Holds => WordMatch::Matches,
            PredicateOutcome::Fails => WordMatch::Misses,
        }
    })
}

/// A pattern bound once, or the comparison's refusal of it, shared by every `Screens` that tests it.
type BoundPattern = Arc<Result<BoundComparison, OperatorFault>>;

/// The compiled-pattern memo the preparation use case holds for the linter's life and shares with every `Screens` it
/// prepares, so a pattern compiles once across workers, languages and calls (decision 10).
struct PatternMemo {
    /// The comparison handed to `PrepareScreensUseCaseImpl::new`, called once per pattern text, never per word.
    compare: Arc<dyn Compare + Send + Sync>,
    /// Each pattern bound so far, by its function and text.
    bound: Mutex<HashMap<(Function, Box<[u8]>), BoundPattern>>,
}

impl PatternMemo {
    /// R-SCR-2, decision 10: the memo build 139 kept per pool thread, held once behind a lock; the lock is taken once
    /// per pattern on its first use in a `Screens` (mirrors
    /// `if let Some(known) = PREPARED.with(|prepared| prepared.borrow().get(&key).cloned()) {`
    /// @2a207464c:crates/ryo/crates/executor/src/pair_summary/regexes.rs:109).
    fn bind(&self, function: Function, text: &[u8]) -> BoundPattern {
        let mut bound = self.bound.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (function, Box::<[u8]>::from(text));
        if let Some(known) = bound.get(&key) {
            return Arc::clone(known);
        }
        let made = Arc::new(self.compare.bind(function, TextBytes(text)));
        bound.insert(key, Arc::clone(&made));
        made
    }
}

/// One pattern of the prepared screens: the comparison and its text, bound on first use.
struct PatternSlot {
    /// `GlobAny` for one glob of a disjunction, `Matches` for a regex.
    function: Function,
    /// The pattern's text.
    text: Box<[u8]>,
    /// The bound form, taken from the memo at the pattern's first use in these screens.
    bound: OnceLock<BoundPattern>,
}

/// The patterns `Screens` keeps, with the use case's memo, so a per-file pass binds a pattern at its first use without
/// a `Compare` of its own.
struct ScreenPatterns {
    /// The use case's memo, shared by every `Screens`.
    memo: Arc<PatternMemo>,
    /// The patterns, indexed as the witness program names them.
    slots: Vec<PatternSlot>,
}

impl ScreenPatterns {
    /// Keeps the use case's memo for the screens it prepares.
    fn new(memo: Arc<PatternMemo>) -> Self {
        Self { memo, slots: Vec::new() }
    }
    /// Findings 2 and 3, L47: a pattern is bound at its first use and kept in a `OnceLock` in the read-only screens; a
    /// pattern that does not bind answers "may match" (mirrors `.get_or_init(|| {`
    /// @2a207464c:crates/ryo/crates/executor/src/pair_summary/regexes.rs:107).
    fn holds(&self, slot: usize, text: TextBytes<'_>) -> PredicateOutcome {
        let pattern = &self.slots[slot];
        let bound = pattern.bound.get_or_init(|| self.memo.bind(pattern.function, &pattern.text));
        match bound.as_ref() {
            Ok(comparison) => comparison.holds(text),
            Err(_) => PredicateOutcome::Holds,
        }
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
    /// The clause words, as text, before a worker binds them.
    clauses: Vec<Box<[u8]>>,
}

/// The requirement cache `ScreenRequirements` holds: one per loaded `Programs`, found or made under its lock.
#[derive(Default)]
struct RequirementCache {
    /// Each rule's requirements made so far, by rule and target.
    held: Mutex<Vec<(RuleOrdinal, RequirementTarget, Arc<RuleRequirements>)>>,
}

impl RequirementCache {
    /// R-SCR-1, decision 9: a rule's requirements are made once per rule and language for the loaded rules and shared
    /// by every worker; the answer says whether this call made them (mirrors
    /// `let mut held = self.requirements.lock().unwrap_or_else(std::sync::PoisonError::into_inner);`
    /// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:135).
    fn find_or_make(
        &self,
        rule: RuleOrdinal,
        target: RequirementTarget,
        make: impl FnOnce() -> RuleRequirements,
    ) -> Arc<RuleRequirements> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, _, found)) = held.iter().find(|(r, t, _)| *r == rule && *t == target) {
            return Arc::clone(found);
        }
        let made = Arc::new(make());
        held.push((rule, target, Arc::clone(&made)));
        made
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
    language: &ScreenLanguage<'_>,
    words: &mut W,
) -> (Screens, Screens) {
    let claimed = use_case.prepare_screens(programs, requirements, bound, ScreenTarget::Claimed(language), words);
    let unclaimed = use_case.prepare_screens(programs, requirements, bound, ScreenTarget::Unclaimed, words);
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
    shared::<ScreenPatterns>();
    shared::<ScreenRequirements>();
    shared::<RequirementCache>();
    sent::<ScreenScratch>();
}

/// R-SCR-2 (decision 10): the preparation use case stays `Send + Sync` holding the shared pattern memo (mirrors
/// `static PREPARED: RefCell<HashMap<(bool, Box<str>), Option<Rc<Matcher>>>> = Default::default();`
/// @2a207464c:crates/ryo/crates/executor/src/pair_summary/regexes.rs:14).
fn use_case_holds_the_memo() {
    shared::<PatternMemo>();
    shared::<Arc<PatternMemo>>();
    shared::<PrepareScreensUseCaseImpl<PriceService<InstrumentsOff>, CompareService<InstrumentsOff>, InstrumentsOff>>();
}

/// Finding 2 (L47): the edge composes the preparation with operators' comparison service and the kit (mirrors
/// `Matcher::Globs(MatchingUseCaseImpl::new().compile_text_globs(&globs), gate)`
/// @2a207464c:crates/ryo/crates/executor/src/pair_summary/regexes.rs:83).
fn composed() -> impl PrepareScreensUseCase {
    let compare = CompareService::new(InstrumentsOff::new());
    let memo = Arc::new(PatternMemo { compare: Arc::new(compare.clone()), bound: Mutex::new(HashMap::new()) });
    let patterns = ScreenPatterns::new(memo);
    let _ = patterns.slots.len();
    PrepareScreensUseCaseImpl::new(PriceService::new(InstrumentsOff::new()), compare, InstrumentsOff::new())
}

/// Finding 4, L47, L72: a cut rule's roots are its crossing steps in the rule's own numbering, mapped to the worker's
/// merged plan through `BoundPrograms::node`; a rule with no cut is rooted at its emit (mirrors
/// `Some(cut) => cut.inputs.clone(),` @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:419).
fn target_nodes(programs: &Programs, bound: &BoundPrograms, rule: RuleOrdinal, out: &mut Vec<PlanNodeId>) {
    match programs.cut(rule) {
        RuleCut::Split(cut) => out.extend(cut.crossing.iter().map(|crossing| bound.node(rule, crossing.step))),
        RuleCut::FileLocal | RuleCut::ProjectOnly => out.push(bound.emit(rule).node),
    }
}

/// The file-local steps a node demand reads (mirrors `Self::Column { step, .. } => out.push(*step),`
/// @2a207464c:crates/ryo/crates/executor/src/finish/session/demand.rs:174).
fn demand_steps(demand: &NodeDemand, out: &mut Vec<StepNumber>) {
    match demand {
        NodeDemand::Column { step, .. } => out.push(*step),
        NodeDemand::Children(inner, _) | NodeDemand::Below(inner, _) | NodeDemand::Above(inner, _) => {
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
        CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => demand_steps(nodes, steps),
        CrossingBound::All | CrossingBound::BelowAncestorDomain(_) => {}
    }
    steps.dedup();
    steps.len()
}

/// Finding 8, L13: a node's own byte span is `TreeRead::span_of` (mirrors
/// `pub fn span_bytes(table: &crate::languages::NodeTable, i: usize) -> std::ops::Range<usize> {`
/// @2a207464c:crates/ryo/crates/executor/src/first.rs:48).
fn span_bytes<T: TreeRead>(tree: &T, at: Position) -> ByteSpan {
    tree.span_of(at)
}

/// N9, L60: relations' stateless unit services are named where called (mirrors
/// `|| relations::service::class_of(rel) == relations::types::Class::Engine`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:87).
fn engine_class(relation: Relation) -> (Class, TreeReading) {
    (DescriptionService::default().class_of(relation), CatalogService::default().tree_reading(relation))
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
    words.text(TextId(u32::MAX)).0.len()
}

/// L23 (proof): the kind and field words the screen's kind walk reads are the driver's, through `PlanInputs` (mirrors
/// `set.insert(run.kind_sym[code]);` @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:394).
fn plan_words<S: Tables, P: PlanInputs<S>>(inputs: &P) -> usize {
    inputs.kind_words().len() + inputs.field_words().len()
}

/// L69 (proof): one `Presence`, the tree's, named through the screen's re-export (mirrors
/// `let (home, absent) = b.absent.get_or_insert_with(|| (id.0, Vec::new()));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:336).
fn one_presence() -> ryo_screen::Presence {
    ryo_tree::Presence::Present
}

/// L72 (proof): the admission carries whether a host table is keyed by file, and a faulted prepare holds an empty
/// program (mirrors `let numbered_host = hosted.iter().any(has_files);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:165).
fn admission_files(admission: &Admission) -> HostFiles {
    let _ = PreparedProgram::default();
    admission.file_cells
}

/// L47 (proof): the screen reads a word's text through the file port (mirrors
/// `return apply(&mut |id| regex.is_match(&symbols[id as usize]));`
/// @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:102).
fn word_length<F: ScreenFile>(file: &F, word: TextId) -> usize {
    file.text(word).0.len()
}
