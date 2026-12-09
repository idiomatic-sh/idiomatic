// Compile probes of domain/relations: its listed interface used the way the moved code uses it.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ryo_relations::syntax_child::SyntaxChildRow;
use ryo_relations::{
    Catalog, Column, DeclarationKind, DeclaredTerm, FileId, Flag, Folder, HostRelationName, Integer,
    Missing, Name, NameRef, NodeId, Relation, ReportText, RowKind, Rows, Symbol, Term, Terms,
    UnknownReason, Value, WordBlock,
};

/// Each catalog item implements RelationsItem with its declared row and column (catalog/types.rs:132-138).
macro_rules! take_catalog {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )+) => {
        pub(super) const CATALOG_WIDTH: usize = 0 $( $( + { let _ = stringify!($item); 1 } )* )+;
        $( $( const _: fn() = || {
            type Item = ryo_relations::$module::$item;
            let _: fn(ryo_relations::$module::$row) -> <Item as ryo_relations::RelationsItem>::Words =
                <Item as ryo_relations::RelationsItem>::words;
            let _: &'static [ryo_relations::$module::$column] = <Item as ryo_relations::RelationsItem>::columns();
            let _: ryo_relations::CatalogMembership = ([] as [ryo_relations::$module::$item; 0]).into();
        }; )* )+
    };
}

/// Review 7. An item's exported macro passes the item and its row declaration (syntax_child/item.rs:13-49).
macro_rules! take_item {
    (item $item:ident, row { $(#[$doc:meta])* $row:ident }, $($rest:tt)*) => {
        pub(super) const ENCODE: fn(ryo_relations::syntax_child::$row) =
            |row| { let _ = <ryo_relations::syntax_child::$item as ryo_relations::RelationsItem>::words(row); };
    };
}

/// External generation mirrors language/src/domain/fillers/types.rs:163,197 at 2a207464c.
mod exported_macros {
    ryo_relations::each_relation!(take_catalog);
    ryo_relations::syntax_child!(take_item);

}

/// The external callback enumerates the full catalog and provides the concrete row encoder (fillers/types.rs:163).
fn expanded_row(row: SyntaxChildRow) {
    const _: [(); 82] = [(); exported_macros::CATALOG_WIDTH];
    (exported_macros::ENCODE)(row);
}

/// Ledger L12 (proof): the sentinel lives beside `ByteSpan` in the table and relations keeps the name by re-export
/// (mirrors `pub const NO_SPAN: Span` @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181).
const NO_SPAN_HERE: ryo_table::ByteSpan = ryo_relations::NO_SPAN;

/// Finding 5 and ledger L20 (proof): the constants moved callers name are public (mirrors
/// `ArgumentSlot::Context => ryo_relations::domain::relations::constants::CONTEXT,`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:77).
fn named_constants() -> (NameRef<'static>, ryo_tree::ChildOrdinal, NameRef<'static>, NameRef<'static>) {
    let _ = (ryo_relations::CONTEXT, ryo_relations::PARENT, ryo_relations::SOURCE, ryo_relations::SYNTAX_ERRORS);
    (ryo_relations::NUMBER, ryo_relations::DIAGNOSTIC_BASE, ryo_relations::UNPARSED, ryo_relations::CONTEXT)
}

/// Ledger L74 (request R-rel-1): the language's moved symbol table names both constants and reads the place bit as
/// `u32::from(CROSS_PLACE)` (mirrors `place: PlaceNumber(CROSS_PLACE | symbol.0),` and `if number.0 & CROSS_PLACE != 0 {`
/// @2a207464c:crates/ryo/crates/language/src/domain/symbols/service.rs:94, :102).
fn cross_place(
    symbol: Symbol,
    number: ryo_relations::PlaceNumber,
) -> (ryo_relations::PlaceNumber, bool, ryo_relations::Origin) {
    let made = ryo_relations::PlaceNumber::from(u32::from(ryo_relations::CROSS_PLACE) | u32::from(symbol));
    (made, u32::from(number) & u32::from(ryo_relations::CROSS_PLACE) != 0, ryo_relations::Origin::Derived(ryo_relations::CROSS_FILE))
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
    matches!(word, ryo_relations::NUMBER) || <&str>::from(word) == "integer"
}

/// Finding 4 (real Rust): Name supports equality, ordering and hashing. The two-place test in tests.tsv checks their semantics
/// (mirrors `impl PartialEq for Name {` @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:126).
fn names_join(left: Name, right: Name) -> (bool, std::cmp::Ordering, HashSet<Name>) {
    let mut seen = HashSet::new();
    seen.insert(left);
    (left == right, left.cmp(&right), seen)
}

/// Finding 4 (real Rust): the hand-written `Display` and `AsRef<Path>` impls the moved code leans on; the text is read
/// through From, as `Deref` to a bare `str` is not carried (mirrors
/// `impl AsRef<std::path::Path> for Folder {` @2a207464c:crates/ryo/crates/relations/src/domain/labels/types.rs:29).
fn written_words(folder: Folder, name: NameRef<'_>, host: &HostRelationName) -> (String, usize, bool) {
    let path: &std::path::Path = folder.as_ref();
    let text = format!("{folder} {name} {host} {} {}", Integer::from(3), Flag::Raised);
    (text, <&str>::from(name).len() + <&str>::from(folder).len(), path.is_relative())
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
fn declaration_symbol(terms: &impl Terms, kind: DeclarationKind) -> Symbol {
    word_of(terms, kind).0
}

/// Note 2 (real Rust): Relation keys an ordered set and Column keys a map holding Value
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
fn column_names(catalog: &impl Catalog, relation: Relation) -> Vec<NameRef<'static>> {
    catalog.columns(relation).iter().copied().map(|column| catalog.column_name(column)).collect()
}

/// Finding 7 (real Rust): an unknown reason widens to a symbol without `as`, through its opaque public conversions (mirrors
/// `Symbol(start_of(WordBlock::Unknown).0 + reason.0 as u32)` @2a207464c:crates/ryo/crates/relations/src/domain/terms/service.rs:77).
fn unknown_after(first: Symbol, reason: UnknownReason) -> Symbol {
    Symbol::from(u32::from(first) + u32::from(u8::from(reason)))
}

/// Finding 7 (real Rust): the declared words are numbered by a `u32` range zipped with the texts, without `as`
/// (mirrors `words_of(block).into_iter().enumerate().map(move |(i, text)| (Symbol(first + i as u32), text))`
/// @2a207464c:crates/ryo/crates/relations/src/domain/terms/service.rs:113).
fn declared_from(first: Symbol, words: Vec<ryo_table::NameText<'static>>) -> Vec<DeclaredTerm> {
    (u32::from(first)..).zip(words).map(|(number, text)| DeclaredTerm { symbol: Symbol::from(number), text }).collect()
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
#[derive(Clone)]
struct SharedSink {
    /// The file whose rows this sink currently accepts.
    current: FileId,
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
        self.partial_at(self.current, report, missing);
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        let note = PartialNote { file, report: <&str>::from(report).to_owned(), missing };
        let mut partials = self.partials.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        partials.entry(u32::from(file)).or_default().push(note);
    }
}

/// Rows<Row> (adapter): a fill is generic over its sink and writes once per row, reporting a partial file with a kind
/// (mirrors `None => rows.partial(languages::ReportText(&UNDECODED), languages::Missing::Any),`
/// @2a207464c:crates/ryo/languages/json/src/domain/relations/collections/relations/string_literal/item.rs:36).
fn fill<W: Rows<SyntaxChildRow>>(sink: &mut W, row: SyntaxChildRow) {
    sink.write(row);
    sink.partial(ryo_relations::UNLOCATED, Missing::Kind(RowKind::from("token")));
}

/// M1.23. Concrete admitted items supply membership, and callers repeat the bound (item.rs:11).
fn membership<I: ryo_relations::RelationsItem>() -> ryo_relations::CatalogMembership
where
    ryo_relations::CatalogMembership: From<[I; 0]>,
{
    ([] as [I; 0]).into()
}

/// Relations' Integer constructor is usable in a constant (parse/fixtures/expected.rs:231-232).
const EXPECTED_INTEGER: Integer = ryo_relations::cells::service::integer_from_le_bytes(7_i64.to_le_bytes());

/// M1.25. The vocabulary holder supports the clone used by callers (values/descriptions/types.rs:175).
fn copied_vocabulary() -> ryo_relations::KindVocabularies {
    ryo_relations::KindVocabularies(Vec::new()).clone()
}

/// Review 9. A fixture walks all six closed sets in order using the public iterator trait (walking.rs:292).
fn vocabulary_lengths() -> [usize; 6] {
    use ryo_relations::{DependencyKind, DependencyOrigin, MappingKind, ParameterKind, ValueKind};
    use strum::IntoEnumIterator;
    [DeclarationKind::iter().len(), DependencyKind::iter().len(), DependencyOrigin::iter().len(),
     MappingKind::iter().len(), ParameterKind::iter().len(), ValueKind::iter().len()]
}

/// Review 19. The capability can key both families of collections (catalog/types.rs:50-52).
fn capability_keys(cap: ryo_relations::OptionalCapability) -> (BTreeSet<ryo_relations::OptionalCapability>, usize) {
    let hashed = HashSet::from([cap]);
    (BTreeSet::from([cap]), hashed.len())
}

/// M1.70 and M1.81. Both place encodings retain their raw bits (language/symbols/service.rs:94-116).
fn name_encodings(index: u32, symbol: Symbol) -> (Name, Name) {
    let mask = u32::from(ryo_relations::CROSS_PLACE);
    let hash = ryo_relations::TextHash::default();
    let logged = ryo_relations::PlaceNumber::from(index & !mask);
    let derived = ryo_relations::PlaceNumber::from(mask | u32::from(symbol));
    (Name { hash, place: logged }, Name { hash, place: derived })
}

/// Review 17. The project entry can write a typed row and retain a file-scoped partial (relations/types.rs:287).
fn project_write(writer: &mut dyn ryo_relations::RowWriter, row: SyntaxChildRow, file: FileId) {
    Rows::<SyntaxChildRow>::write(writer, row);
    Rows::<SyntaxChildRow>::partial_at(writer, file, ryo_relations::UNLOCATED, Missing::Any);
}

/// Edge-selected units can be copied into two caller environments (relations/service.rs:52-75).
fn copied_units() {
    fn copies<T: Copy + Default>() -> [T; 2] {
        let unit = T::default();
        [unit, unit]
    }
    let _ = copies::<ryo_relations::CatalogService>();
    let _ = copies::<ryo_relations::DescriptionService>();
    let _ = copies::<ryo_relations::TermsService>();
    let _ = copies::<ryo_relations::CellsService>();
    fn same<T: Copy + Eq>(value: T) -> bool { [value; 2][0] == value }
    assert!(same(ryo_relations::TreeReading::Nodes));
}

/// A file-scoped partial retains its spelling and kind across writes (relations/types.rs:281-295).
fn retained(sink: &SharedSink, file: FileId) -> Vec<(FileId, String, Missing)> {
    let notes = sink.partials.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    notes.get(&u32::from(file)).into_iter().flatten()
        .map(|note| (note.file, note.report.clone(), note.missing.clone())).collect()
}

/// Needs-notes is a method on the injected description at project population (check_session/project.rs:62).
fn project_needs<C: Catalog, D: ryo_relations::Description>(
    catalog: &C, description: &D, relation: Relation,
) -> (ryo_relations::RowScope, ryo_relations::RelationNotes) {
    (catalog.scope_of(relation), description.needs_notes(relation))
}

/// The moved owned spelling can be created, borrowed repeatedly and consumed (values/descriptions/types.rs:126).
fn owned_spelling(raw: String) -> String {
    let name = ryo_relations::LanguageName::from(raw);
    let borrowed: &str = name.as_ref();
    assert_eq!(borrowed, name.as_ref());
    String::from(name)
}

/// The item tests compare the encoder's borrowed row during TableWrite::row (syntax_child/item_test.rs).
struct ExpectedRow<'a> {
    /// The case supplies an independent expectation in catalog column order.
    expected: &'a [ryo_table::CellWord],
    /// A missing or duplicate write fails the case.
    writes: usize,
}

impl ryo_table::TableWrite for ExpectedRow<'_> {
    type Table = usize;

    fn row(&mut self, cells: &[ryo_table::CellWord]) {
        assert_eq!(cells, self.expected);
        self.writes += 1;
    }

    fn column(&mut self, _: Vec<ryo_table::CellWord>) {
        panic!("expected a row")
    }

    fn gather(&mut self, _: &impl ryo_table::TableColumns, _: &[ryo_table::RowNumber], _: &[ryo_table::ColumnNumber]) {
        panic!("expected a row")
    }

    fn append(&mut self, _: &impl ryo_table::TableColumns) {
        panic!("expected a row")
    }

    fn finish(self) -> usize {
        self.writes
    }
}

/// Each relation's typed row travels through the local table writer once, without storing its cells.
fn check_encoded_row<I>(row: I::Row, expected: &[ryo_table::CellWord])
where
    I: ryo_relations::RelationsItem,
    ryo_relations::CatalogMembership: From<[I; 0]>,
{
    use ryo_table::TableWrite;

    let mut writer = ExpectedRow { expected, writes: 0 };
    writer.row(I::words(row).as_ref());
    assert_eq!(writer.finish(), 1);
}
