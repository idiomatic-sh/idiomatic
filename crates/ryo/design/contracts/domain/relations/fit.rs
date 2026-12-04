// Compile probes of domain/relations: its listed interface used the way the moved code uses it.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ryo_relations::syntax_child::SyntaxChildRow;
use ryo_relations::{
    Catalog, CatalogService, Column, DeclarationKind, DeclaredTerm, FileId, Flag, Folder, HostRelationName, Integer,
    Missing, Name, NameRef, NodeId, Relation, ReportText, RowKind, Rows, Symbol, Term, Terms, TermsService,
    UnknownReason, Value, WordBlock,
};

/// A callback the catalog's list macros hand the catalog to; it takes any tokens, as a language's generated code does.
macro_rules! take_catalog {
    ($($tokens:tt)*) => {};
}

/// Finding 3 and ledger L19 (proof): `each_relation!(cb)` expands `$crate::relation_names!` in this crate, and a
/// language expands an item's declaration macro by path (mirrors
/// `$( $( ::ryo_relations::$module!($crate::filler_method, $module); )* )*`
/// @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:197).
mod exported_macros {
    ryo_relations::each_relation!(take_catalog);
    ryo_relations::relation_names!(take_catalog);
    ryo_relations::syntax_child!(take_catalog);
    take_catalog! { syntax { SyntaxChild syntax_child SyntaxChildRow SyntaxChildColumn ; } }
}

/// Ledger L12 (proof): the sentinel lives beside `ByteSpan` in the table and relations keeps the name by re-export
/// (mirrors `pub const NO_SPAN: Span` @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181).
const NO_SPAN_HERE: ryo_table::ByteSpan = ryo_relations::NO_SPAN;
/// Ledger L12 (proof): the table's own name for the same sentinel.
const NO_SPAN_THERE: ryo_table::ByteSpan = ryo_table::NO_SPAN;

/// Finding 5 and ledger L20 (proof): the constants moved callers name are public (mirrors
/// `ArgumentSlot::Context => ryo_relations::domain::relations::constants::CONTEXT,`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:77).
fn named_constants() -> (NameRef<'static>, ryo_tree::ChildOrdinal, NameRef<'static>, NameRef<'static>) {
    let _ = (ryo_relations::CONTEXT, ryo_relations::PARENT, ryo_relations::SOURCE, ryo_relations::SYNTAX_ERRORS);
    (ryo_relations::NUMBER, ryo_relations::DIAGNOSTIC_BASE, ryo_relations::UNPARSED, ryo_relations::CONTEXT)
}

/// Ledger L74 (request R-rel-1): the language's moved symbol table names both constants and reads the place bit as
/// `CROSS_PLACE.0` (mirrors `place: PlaceNumber(CROSS_PLACE | symbol.0),` and `if number.0 & CROSS_PLACE != 0 {`
/// @2a207464c:crates/ryo/crates/language/src/domain/symbols/service.rs:94, :102).
fn cross_place(
    symbol: Symbol,
    number: ryo_relations::PlaceNumber,
) -> (ryo_relations::PlaceNumber, bool, ryo_relations::Origin) {
    let made = ryo_relations::PlaceNumber(ryo_relations::CROSS_PLACE.0 | symbol.0);
    (made, number.0 & ryo_relations::CROSS_PLACE.0 != 0, ryo_relations::Origin::Derived(ryo_relations::CROSS_FILE))
}

/// Request V1 (validate): a hosted declaration compares and prints, as validate's request needs (mirrors
/// `#[derive(Clone, Debug, PartialEq, Eq)]` @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:4).
fn hosted_twice(declared: &ryo_relations::HostedRelation) -> (bool, String) {
    (declared.clone() == *declared, format!("{declared:?}"))
}

/// Finding 5 (real Rust): ryoql matches a word against `NUMBER` as a pattern, which needs the derived `PartialEq, Eq`
/// (mirrors `"integer" | ryo_relations::domain::relations::constants::NUMBER => {`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:259).
fn is_number_word(word: NameRef<'_>) -> bool {
    matches!(word, ryo_relations::NUMBER | NameRef("integer"))
}

/// Finding 4 (real Rust): a cross-file name is equal, ordered and hashed by its hash alone, so it keys a set and sorts
/// (mirrors `impl PartialEq for Name {` @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:126).
fn names_join(left: Name, right: Name) -> (bool, std::cmp::Ordering, HashSet<Name>) {
    let mut seen = HashSet::new();
    seen.insert(left);
    (left == right, left.cmp(&right), seen)
}

/// Finding 4 (real Rust): the hand-written `Display` and `AsRef<Path>` impls the moved code leans on; the text is read
/// through `.0`, as `Deref` to a bare `str` is not carried (mirrors
/// `impl AsRef<std::path::Path> for Folder {` @2a207464c:crates/ryo/crates/relations/src/domain/labels/types.rs:29).
fn written_words(folder: Folder, name: NameRef<'_>, host: &HostRelationName) -> (String, usize, bool) {
    let path: &std::path::Path = folder.as_ref();
    let text = format!("{folder} {name} {host} {} {}", Integer(3), Flag::Raised);
    (text, name.0.len() + folder.0.len(), path.is_relative())
}

/// Finding 4 (real Rust): `Term`'s block, number and text, the three members `term_symbol` reads (mirrors
/// `Symbol(start_of(T::BLOCK).0 + term.number().0)` @2a207464c:crates/ryo/crates/relations/src/domain/terms/service.rs:70).
fn word_of<T: Term, S: Terms>(
    terms: &S,
    term: T,
) -> (Symbol, WordBlock, ryo_tree::ChildOrdinal, ryo_table::NameText<'static>) {
    (terms.term_symbol(term), T::BLOCK, term.number(), term.text())
}

/// Finding 4 (real Rust): a language writes a declaration kind through the unit service (mirrors
/// `.find(|kind| languages::term_symbol(*kind) == symbol)` @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:300).
fn declaration_symbol(kind: DeclarationKind) -> Symbol {
    word_of(&TermsService::default(), kind).0
}

/// Note 2 (real Rust): relations, columns and cells key ordered and hashed collections, as their derives allow
/// (mirrors `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]` on `Relation`
/// @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:242).
fn keyed(relation: Relation, column: Column, cell: Value) -> (BTreeSet<Relation>, HashMap<Column, Value>) {
    (BTreeSet::from([relation]), HashMap::from([(column, cell)]))
}

/// Finding 8 and ruling R4 (real Rust): `columns` answers a static slice, so a row's width and a bound column's name
/// borrow nothing per call (mirrors `let (row, after) = rest.split_at(columns(*relation).len());`
/// @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/collect.rs:49 and
/// `let label = catalog::column_name(catalog::columns(relation)[column]).0;`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:127).
fn widths<R: Catalog>(catalog: &R, relation: Relation, at: usize) -> (usize, Vec<NameRef<'static>>) {
    let columns: &'static [Column] = catalog.columns(relation);
    let named = columns.get(at).map(|column| catalog.column_name(*column)).into_iter().collect();
    (columns.len(), named)
}

/// Finding 8 (real Rust): a caller that mapped the old `Vec` adds `.copied()` (mirrors
/// `columns(relation).into_iter().map(` @2a207464c:crates/ryo/crates/executor/src/finish.rs:419).
fn column_names(relation: Relation) -> Vec<NameRef<'static>> {
    let catalog = CatalogService::default();
    catalog.columns(relation).iter().copied().map(|column| catalog.column_name(column)).collect()
}

/// Finding 7 (real Rust): an unknown reason widens to a symbol without `as`, still in a `const fn` (mirrors
/// `Symbol(start_of(WordBlock::Unknown).0 + reason.0 as u32)` @2a207464c:crates/ryo/crates/relations/src/domain/terms/service.rs:77).
const fn unknown_after(first: Symbol, reason: UnknownReason) -> Symbol {
    Symbol(first.0 + u32::from_le_bytes([reason.0, 0, 0, 0]))
}

/// Finding 7 (real Rust): the declared words are numbered by a `u32` range zipped with the texts, without `as`
/// (mirrors `words_of(block).into_iter().enumerate().map(move |(i, text)| (Symbol(first + i as u32), text))`
/// @2a207464c:crates/ryo/crates/relations/src/domain/terms/service.rs:113).
fn declared_from(first: Symbol, words: Vec<ryo_table::NameText<'static>>) -> Vec<DeclaredTerm> {
    (first.0..).zip(words).map(|(number, text)| DeclaredTerm { symbol: Symbol(number), text }).collect()
}

/// What a writer keeps of one file's partial reports: the report and what it says is missing.
struct PartialNote {
    /// The file the report is about.
    file: FileId,
    /// The report's text.
    report: String,
    /// Which rows may be missing.
    missing: Missing,
}

/// A row sink as outbound/language's filler writer holds one: rows of one relation shared across clones, partial
/// reports kept per file (mirrors `rows: &mut dyn Rows<<I::Relation as RelationsItem>::Row>,`
/// @2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:54, generic in the new tree).
#[derive(Clone, Default)]
struct SharedSink {
    /// Each written row's parent, child pair, in write order.
    rows: Arc<Mutex<Vec<(NodeId, NodeId)>>>,
    /// The partial reports, per file.
    partials: Arc<Mutex<HashMap<u32, Vec<PartialNote>>>>,
}

impl Rows<SyntaxChildRow> for SharedSink {
    fn write(&mut self, row: SyntaxChildRow) {
        self.rows.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((row.parent, row.child));
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.partial_at(ryo_relations::NO_FILE, report, missing);
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        let note = PartialNote { file, report: report.0.to_owned(), missing };
        let mut partials = self.partials.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        partials.entry(file.0).or_default().push(note);
    }
}

/// Rows<Row> (adapter): a fill is generic over its sink and writes once per row, reporting a partial file with a kind
/// (mirrors `None => rows.partial(languages::ReportText(&UNDECODED), languages::Missing::Any),`
/// @2a207464c:crates/ryo/languages/json/src/domain/relations/collections/relations/string_literal/item.rs:36).
fn fill<W: Rows<SyntaxChildRow>>(sink: &mut W, row: SyntaxChildRow) {
    sink.write(row);
    sink.partial(ryo_relations::UNLOCATED, Missing::Kind(RowKind("token")));
}
