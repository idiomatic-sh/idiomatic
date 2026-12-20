//! Frozen-routes verification for `ryo_python`: compares every catalog relation, `indent-region`,
//! completeness verdict, node-table projection, token word, language metadata line, and spelled-kind
//! coverage against the frozen records in `tests/frozen/` and `tests/fixtures/unreachable_kinds.tsv`.
use super::tables_fake::ColumnSink;
use super::wiring;
use crate::support::observe::Observe as _;
use crate::support::tables_fake::{self, CheckFile};
use ryo_language::ByteSpan;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::Expansions;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::NameRef;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TextId;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{Result as FmtResult, Write as _};
use std::path::{Path, PathBuf};

/// Silent `Instruments` kit for route verification.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// 1-based line and byte-column coordinates matching build-139 frozen digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    /// 1-based line number.
    line: u32,
    /// 1-based byte column.
    column: u32,
}

/// Rendered cell matching the exact `Debug` representation of build-139's `Want` enum.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Want {
    /// Unlocated span.
    Unlocated,
    /// Canonical node hash.
    Node(u32),
    /// String spelling.
    Name(String),
    /// Unknown reason spelling.
    Unknown(String),
    /// File path.
    File(String),
    /// Located span.
    Span(Point, Point),
    /// Integer cell.
    Number(i64),
    /// Boolean flag cell.
    Flag(bool),
}

/// Loaded fixture sample.
struct Sample {
    /// Normalized path relative to `tests/fixtures/`.
    path: String,
    /// Raw file bytes.
    bytes: Vec<u8>,
}

/// Node identity hash matching build-139's `key_hash`.
fn key_hash(key: (u32, u32, u16)) -> u32 {
    let mut hasher = Sha256::new();
    hasher.update(key.0.to_le_bytes());
    hasher.update(key.1.to_le_bytes());
    hasher.update(key.2.to_le_bytes());
    let bytes = hasher.finalize();
    let prefix: [u8; 4] = [
        bytes.first().copied().unwrap_or_default(),
        bytes.get(1_usize).copied().unwrap_or_default(),
        bytes.get(2_usize).copied().unwrap_or_default(),
        bytes.get(3_usize).copied().unwrap_or_default(),
    ];
    u32::from_le_bytes(prefix)
}

/// Computes `(row_count, 32-hex-char SHA-256 prefix)` over sorted rendered rows and causes.
fn digest(mut rows: Vec<String>, causes: &[String]) -> (usize, String) {
    rows.sort_unstable();
    let count = rows.len();
    let mut hasher = Sha256::new();
    for row in &rows {
        hasher.update(row.as_bytes());
        hasher.update(b"\n");
    }
    for cause in causes {
        hasher.update(b"partial: ");
        hasher.update(cause.as_bytes());
        hasher.update(b"\n");
    }
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(32_usize);
    for byte in bytes.iter().take(16_usize) {
        let _written: FmtResult = write!(hex, "{byte:02x}");
    }
    (count, hex)
}

/// 1-based line and byte column of `offset` in `text`.
fn point_of(text: &[u8], offset: u32) -> Point {
    let end = usize::try_from(offset).unwrap_or(usize::MAX);
    let before = text.get(..end).unwrap_or(text);
    let line = before
        .split(|byte| *byte == b'\n')
        .count()
        .saturating_sub(1);
    let column = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(before.len(), |last| before.len() - last - 1);
    Point {
        line: u32::try_from(line + 1).unwrap_or(u32::MAX),
        column: u32::try_from(column + 1).unwrap_or(u32::MAX),
    }
}

/// Decodes a `Symbol` cell from a per-file `Dictionary` (handling catalog terms and unknown reasons).
fn decode_dict_symbol(
    symbol: Symbol,
    words: &Dictionary,
    terms: &HashMap<Symbol, &'static str>,
    unknowns: &[UnknownName],
) -> Want {
    let raw = u32::from(symbol);
    if raw == u32::MAX {
        return Want::Name(String::new());
    }
    if let Some(term_text) = terms.get(&symbol) {
        return Want::Name((*term_text).to_owned());
    }
    for entry in unknowns {
        if ryo_provider_fixtures::terms(QuietKit).unknown_symbol(entry.reason) == symbol {
            return Want::Unknown(<&str>::from(entry.text).to_owned());
        }
    }
    let bytes = TextBytes::from(&words[TextId::from(raw)]);
    let text = std::str::from_utf8(<&[u8]>::from(bytes)).unwrap_or_default();
    Want::Name(text.to_owned())
}

/// Decodes one cell word into a `Want` value.
fn decode_cell(
    kind: CellKind,
    bits: CellWord,
    words: &Dictionary,
    terms: &HashMap<Symbol, &'static str>,
    shown: &str,
    source: &[u8],
    unknowns: &[UnknownName],
) -> Want {
    match ryo_provider_fixtures::cells(QuietKit).decode(kind, bits) {
        Value::Node(node) => Want::Node(u32::from(
            ryo_provider_fixtures::cells(QuietKit).node_position(node),
        )),
        Value::Symbol(symbol) => decode_dict_symbol(symbol, words, terms, unknowns),
        Value::File(file) if file == FileId::NO_FILE => Want::File(String::new()),
        Value::File(_) => Want::File(shown.to_owned()),
        Value::Span(span) => {
            if span.start == ByteSpan::NO_SPAN.start && span.end == ByteSpan::NO_SPAN.end {
                Want::Unlocated
            } else {
                Want::Span(
                    point_of(source, u32::from(span.start)),
                    point_of(source, u32::from(span.end)),
                )
            }
        }
        Value::Number(number) => Want::Number(i64::from(number)),
        Value::Flag(flag) => Want::Flag(flag == Flag::Raised),
        Value::Name(_) => Want::Name(String::new()),
    }
}

/// Canonicalizes node columns of `raw_rows` using `key_of` and class-representative least-key normalization.
fn canonicalize_rows(
    kinds: &[CellKind],
    raw_rows: &mut [Vec<u64>],
    representative_col: Option<usize>,
    key_of: &impl Fn(u32) -> (u32, u32, u16),
) {
    let node_pos = |bits: u64| u32::try_from(bits & 0xffff_ffff).unwrap_or(u32::MAX);
    let rep = representative_col
        .filter(|&col| kinds.get(col).is_some_and(|&kind| kind == CellKind::Node));
    let mut least: HashMap<u32, (u32, u32, u16)> = HashMap::new();
    if let Some(at) = rep {
        for row in raw_rows.iter() {
            if let (Some(&first), Some(&rep_bits)) = (row.first(), row.get(at)) {
                let key = key_of(node_pos(first));
                let _held: &mut (u32, u32, u16) = least
                    .entry(node_pos(rep_bits))
                    .and_modify(|held| *held = (*held).min(key))
                    .or_insert(key);
            }
        }
    }
    for row in raw_rows.iter_mut() {
        for (col, (&kind, bits)) in kinds.iter().zip(row.iter_mut()).enumerate() {
            if kind == CellKind::Node {
                let key = if rep == Some(col) {
                    least
                        .get(&node_pos(*bits))
                        .copied()
                        .unwrap_or_else(|| key_of(node_pos(*bits)))
                } else {
                    key_of(node_pos(*bits))
                };
                *bits = u64::from(key_hash(key));
            }
        }
    }
}

/// Shared decoding context for rendering one file's relation columns.
struct ColumnRenderContext<'a> {
    /// Per-file dictionary for decoding `Symbol` cells.
    words: &'a Dictionary,
    /// Catalog term symbols mapped to their text spellings.
    terms: &'a HashMap<Symbol, &'static str>,
    /// Logical file path shown in `File` cells.
    shown: &'a str,
    /// Source file bytes for span line/column resolution.
    source: &'a [u8],
    /// Language unknown-reason vocabulary.
    unknowns: &'a [UnknownName],
}

/// Computes `(count, digest)` for a filled column sink.
fn render_columns(
    kinds: &[CellKind],
    sink: &ColumnSink,
    representative_col: Option<usize>,
    context: &ColumnRenderContext<'_>,
    key_of: &impl Fn(u32) -> (u32, u32, u16),
    causes: &[String],
) -> (usize, String) {
    let row_count = sink.columns.first().map_or(0_usize, Vec::len);
    let mut raw_rows: Vec<Vec<u64>> = Vec::with_capacity(row_count);
    for row_index in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for col in &sink.columns {
            if let Some(&word) = col.get(row_index) {
                row.push(u64::from(word));
            }
        }
        raw_rows.push(row);
    }
    canonicalize_rows(kinds, &mut raw_rows, representative_col, key_of);
    let mut rendered: Vec<String> = Vec::with_capacity(row_count);
    for row in raw_rows {
        let cells: Vec<Want> = kinds
            .iter()
            .zip(row)
            .map(|(&kind, bits)| {
                decode_cell(
                    kind,
                    CellWord::from(bits),
                    context.words,
                    context.terms,
                    context.shown,
                    context.source,
                    context.unknowns,
                )
            })
            .collect();
        rendered.push(format!("{cells:?}"));
    }
    digest(rendered, causes)
}

/// Normalizes a fixture input filename matching `findings::read_as`.
fn read_as(path: &str) -> String {
    let (folder, name) = path
        .rsplit_once('/')
        .map_or(("", path), |(folder, name)| (folder, name));
    match name.strip_prefix("input.") {
        Some(rest) if rest.contains('.') && folder.is_empty() => rest.to_owned(),
        Some(rest) if rest.contains('.') => format!("{folder}/{rest}"),
        Some(_) | None => path.to_owned(),
    }
}

/// Collects every `input.*` file inside `folder`, sorted.
fn inputs_in(folder: &Path) -> Vec<PathBuf> {
    if !folder.is_dir() {
        return Vec::new();
    }
    let entries = std::fs::read_dir(folder);
    assert!(
        entries.is_ok(),
        "failed to read fixture directory {}: {:?}",
        folder.display(),
        entries.err()
    );
    let Ok(entries) = entries else {
        return Vec::new();
    };
    let mut inputs: Vec<PathBuf> = entries
        .filter_map(|entry| {
            assert!(
                entry.is_ok(),
                "failed to read directory entry in {}: {:?}",
                folder.display(),
                entry.as_ref().err()
            );
            entry.ok().map(|dir_entry| dir_entry.path())
        })
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("input."))
        })
        .collect();
    inputs.sort();
    inputs
}

/// Collects every fixture sample under `fixtures` in sorted order (matching `samples::routes_samples`).
fn routes_samples(fixtures: &Path) -> Vec<Sample> {
    let mut paths = Vec::new();
    let relations_dir = fixtures.join("relations");
    if relations_dir.is_dir() {
        let entries = std::fs::read_dir(&relations_dir);
        assert!(
            entries.is_ok(),
            "failed to read {}: {:?}",
            relations_dir.display(),
            entries.err()
        );
        if let Ok(entries) = entries {
            let mut folders: Vec<PathBuf> = entries
                .filter_map(|entry| {
                    assert!(
                        entry.is_ok(),
                        "failed to read relations dir entry: {:?}",
                        entry.as_ref().err()
                    );
                    entry.ok().map(|dir_entry| dir_entry.path())
                })
                .collect();
            folders.sort();
            for folder in folders {
                paths.extend(inputs_in(&folder));
            }
        }
    }
    for sub in ["allocation", "spelled"] {
        let dir = fixtures.join(sub);
        if dir.is_dir() {
            let entries = std::fs::read_dir(&dir);
            assert!(
                entries.is_ok(),
                "failed to read {}: {:?}",
                dir.display(),
                entries.err()
            );
            if let Ok(entries) = entries {
                let mut files: Vec<PathBuf> = entries
                    .filter_map(|entry| {
                        assert!(
                            entry.is_ok(),
                            "failed to read {sub} dir entry: {:?}",
                            entry.as_ref().err()
                        );
                        entry.ok().map(|dir_entry| dir_entry.path())
                    })
                    .filter(|path| path.is_file())
                    .collect();
                files.sort();
                paths.extend(files);
            }
        }
    }
    let mut samples = Vec::with_capacity(paths.len());
    for path in paths {
        let bytes = std::fs::read(&path);
        assert!(bytes.is_ok(), "failed to read sample {}", path.display());
        let within = path.strip_prefix(fixtures);
        assert!(
            within.is_ok(),
            "sample {} not under {}",
            path.display(),
            fixtures.display()
        );
        if let (Ok(bytes), Ok(within)) = (bytes, within) {
            let joined = within
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            samples.push(Sample {
                path: read_as(&joined),
                bytes,
            });
        }
    }
    samples.sort_by(|left, right| left.path.cmp(&right.path));
    samples
}

/// Strips `#` header lines and optional trailing adjudication annotations from a frozen file,
/// verifying its `# lines: N` declaration.
fn frozen_body(path: &Path, columns: Option<usize>) -> Vec<String> {
    let content = std::fs::read_to_string(path);
    assert!(content.is_ok(), "missing frozen file {}", path.display());
    let Ok(content) = content else {
        return Vec::new();
    };
    let mut declared: Option<usize> = None;
    let mut body = Vec::new();
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("# lines:") {
            declared = rest.trim().parse::<usize>().ok();
        } else if !line.starts_with('#') && !line.is_empty() {
            let trimmed = match columns {
                Some(limit) => line.split('\t').take(limit).collect::<Vec<_>>().join("\t"),
                None => line.to_owned(),
            };
            body.push(trimmed);
        } else {
            // Skip comments and blank lines.
        }
    }
    if let Some(expected_count) = declared {
        assert_eq!(
            body.len(),
            expected_count,
            "frozen file {} declared {expected_count} lines but contains {}",
            path.display(),
            body.len()
        );
    }
    body
}

/// Formats `Coverage` into build-139's `Option<AbsenceCause>` debug string for `metadata.tsv`,
/// while updating exact `Answers` vs `Elsewhere` vs `Absent` counts so the two are never conflated.
fn absence_text(
    coverage: Coverage,
    answered: &mut usize,
    elsewhere: &mut usize,
    absent: &mut usize,
) -> String {
    match coverage {
        Coverage::Answers => {
            *answered = answered.saturating_add(1_usize);
            "None".to_owned()
        }
        Coverage::Elsewhere => {
            *elsewhere = elsewhere.saturating_add(1_usize);
            "None".to_owned()
        }
        Coverage::Absent(cause) => {
            *absent = absent.saturating_add(1_usize);
            format!("Some({cause:?})")
        }
    }
}

/// Formats `Expansions` into build-139's boolean string for `metadata.tsv`.
const fn expansion_flag(expansions: Expansions) -> bool {
    match expansions {
        Expansions::Included => true,
        Expansions::Excluded => false,
    }
}

/// Representative column for relations with opaque node-representative equivalence classes.
const fn representative_column(relation: Relation) -> Option<usize> {
    if matches!(relation, Relation::ExpressionShape | Relation::ConstantKey) {
        Some(1_usize)
    } else {
        None
    }
}

/// Borrowed metadata for rendering tree and child projection rows.
struct TreeProjectionContext<'a> {
    /// Walked file tree.
    tree: &'a FileColumns,
    /// Per-element spelled word symbols.
    file_words: &'a [Symbol],
    /// Field name vocabulary.
    fields: &'a FieldNames,
    /// Syntax kind name vocabulary.
    kind_names: &'a [NameText<'static>],
    /// Shared symbol table.
    symbols: &'a Symbols,
    /// Logical file path shown in `File` cells.
    shown: &'a str,
    /// Raw source bytes.
    source: &'a [u8],
}

/// Builds `(tree_rows, child_rows)` digests for the first `limit` elements of `ctx.tree`.
fn tree_and_child_rows(
    ctx: &TreeProjectionContext<'_>,
    limit: usize,
) -> (Vec<String>, Vec<String>) {
    let codes = FileSummary::from(ctx.tree).kinds;
    let key = |at: u32| -> (u32, u32, u16) {
        let slot = usize::try_from(at).unwrap_or(usize::MAX);
        let Some(&code) = codes.get(slot) else {
            return (u32::MAX, u32::MAX, u16::MAX);
        };
        let span = Element::from((ctx.tree, Position::from(at))).span;
        (u32::from(span.start), u32::from(span.end), u16::from(code))
    };
    let mut tree_rows = Vec::with_capacity(limit);
    let mut child_rows = Vec::with_capacity(limit);
    for (at, &code) in codes.iter().take(limit).enumerate() {
        let pos = Position::from(u32::try_from(at).unwrap_or(u32::MAX));
        let kind_name = ctx
            .kind_names
            .get(usize::from(u16::from(code)))
            .map_or("", |name| <&str>::from(*name))
            .to_owned();
        let word_text = ctx
            .file_words
            .get(at)
            .copied()
            .filter(|&sym| sym != Symbol::NO_SYMBOL)
            .and_then(|sym| {
                match wiring::table(QuietKit).text_of(ctx.symbols, ByteSlice::from(ctx.source), sym)
                {
                    SymbolText::Text(text) => Some(<&str>::from(text).to_owned()),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => None,
                }
            })
            .unwrap_or_default();
        let span = Element::from((ctx.tree, pos)).span;
        let span_want =
            if span.start == ByteSpan::NO_SPAN.start && span.end == ByteSpan::NO_SPAN.end {
                Want::Unlocated
            } else {
                Want::Span(
                    point_of(ctx.source, u32::from(span.start)),
                    point_of(ctx.source, u32::from(span.end)),
                )
            };
        let id = key_hash(key(u32::from(pos)));
        let row = vec![
            Want::Node(id),
            Want::Name(kind_name),
            Want::Name(word_text),
            Want::File(ctx.shown.to_owned()),
            span_want,
        ];
        tree_rows.push(format!("{row:?}"));

        let parent = Element::from((ctx.tree, pos)).parent;
        if parent != pos {
            let field_name = ctx
                .fields
                .0
                .get(usize::from(u16::from(Element::from((ctx.tree, pos)).field)))
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let child_row = vec![
                Want::Node(key_hash(key(u32::from(parent)))),
                Want::Node(id),
                Want::Number(i64::from(u32::from(Element::from((ctx.tree, pos)).ordinal))),
                Want::Name(field_name),
                Want::File(ctx.shown.to_owned()),
            ];
            child_rows.push(format!("{child_row:?}"));
        }
    }
    (tree_rows, child_rows)
}

/// Extracts node-table projections (`SyntaxTree`, `SyntaxChild`, `SemanticSyntax`, `SemanticChild`)
/// and spelled token `words` digest matching build-139's `adapter.digests`.
fn adapter_digests(
    walk: &impl WalkEngineServicePort,
    tree: &FileColumns,
    file_words: &[Symbol],
    fields: &FieldNames,
    symbols: &Symbols,
    shown: &str,
    source: &[u8],
) -> Vec<(String, usize, String)> {
    let kind_names = walk.vocabulary().kinds;
    let codes = FileSummary::from(tree).kinds;
    let count = codes.len();
    let own = usize::try_from(u32::from(FileSummary::from(tree).own_end))
        .unwrap_or(count)
        .min(count);

    let key = |at: u32| -> (u32, u32, u16) {
        let slot = usize::try_from(at).unwrap_or(usize::MAX);
        let Some(&code) = codes.get(slot) else {
            return (u32::MAX, u32::MAX, u16::MAX);
        };
        let span = Element::from((tree, Position::from(at))).span;
        (u32::from(span.start), u32::from(span.end), u16::from(code))
    };

    let mut spelled = Vec::new();
    for at in 0..count {
        if let Some(&sym) = file_words.get(at)
            && sym != Symbol::NO_SYMBOL
            && let SymbolText::Text(text) =
                wiring::table(QuietKit).text_of(symbols, ByteSlice::from(source), sym)
        {
            let pos = u32::try_from(at).unwrap_or(u32::MAX);
            spelled.push(format!("{:?} {:?}", key(pos), Some(<&str>::from(text))));
        }
    }
    let (word_count, word_hex) = digest(spelled, &[]);
    let projection = TreeProjectionContext {
        tree,
        file_words,
        fields,
        kind_names: &kind_names.0,
        symbols,
        shown,
        source,
    };
    let (syntax_tree, syntax_child) = tree_and_child_rows(&projection, own);
    let (semantic_syntax, semantic_child) = tree_and_child_rows(&projection, count);

    let (syntax_tree_count, syntax_tree_hex) = digest(syntax_tree, &[]);
    let (syntax_child_count, syntax_child_hex) = digest(syntax_child, &[]);
    let (semantic_tree_count, semantic_tree_hex) = digest(semantic_syntax, &[]);
    let (semantic_child_count, semantic_child_hex) = digest(semantic_child, &[]);

    vec![
        ("SyntaxTree".to_owned(), syntax_tree_count, syntax_tree_hex),
        (
            "SyntaxChild".to_owned(),
            syntax_child_count,
            syntax_child_hex,
        ),
        (
            "SemanticSyntax".to_owned(),
            semantic_tree_count,
            semantic_tree_hex,
        ),
        (
            "SemanticChild".to_owned(),
            semantic_child_count,
            semantic_child_hex,
        ),
        (
            "words".to_owned(),
            0_usize,
            format!("{word_count}:{word_hex}"),
        ),
    ]
}

/// Checks spelled-kind coverage against `tests/fixtures/unreachable_kinds.tsv`.
fn check_spelled_coverage(
    walk: &impl WalkEngineServicePort,
    samples: &[Sample],
    exemptions_path: &Path,
) {
    let names = walk.vocabulary().kinds;
    let name_of = |code: u16| -> String {
        names
            .0
            .get(usize::from(code))
            .map_or_else(|| format!("#{code}"), |name| <&str>::from(*name).to_owned())
    };
    let mut spelled: BTreeSet<String> = BTreeSet::new();
    for code in 0..names.0.len() {
        let code_u16 = u16::try_from(code).unwrap_or(u16::MAX);
        if walk.spells(KindBits::from(code_u16)) == TextCarriage::Carries {
            let _inserted: bool = spelled.insert(name_of(code_u16));
        }
    }
    let mut seen_text: BTreeSet<String> = BTreeSet::new();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    for sample in samples {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(sample.path.as_str()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(sample.bytes.as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let _visit_result: Result<(), WalkError> =
            reader.visit(request, &mut symbols, &mut |file, _symbols| {
                for (at, &code) in FileSummary::from(file.tree).kinds.iter().enumerate() {
                    if file
                        .words
                        .get(at)
                        .is_some_and(|&word| word != Symbol::NO_SYMBOL)
                    {
                        let _inserted: bool = seen_text.insert(name_of(u16::from(code)));
                    }
                }
            });
    }

    let exemptions = std::fs::read_to_string(exemptions_path);
    assert!(exemptions.is_ok(), "missing {}", exemptions_path.display());
    let Ok(exemptions) = exemptions else {
        return;
    };
    let mut listed: BTreeMap<String, String> = BTreeMap::new();
    let mut failures = Vec::new();
    for line in exemptions
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
    {
        match line.split_once('\t') {
            Some((kind, reason)) if !reason.trim().is_empty() => {
                let key = kind.trim().to_owned();
                if listed
                    .insert(key.clone(), reason.trim().to_owned())
                    .is_some()
                {
                    failures.push(format!("unreachable_kinds.tsv: duplicate entry `{key}`"));
                }
            }
            _ => failures.push(format!("unreachable_kinds.tsv: `{line}` has no reason")),
        }
    }
    let uncovered: Vec<&String> = spelled
        .iter()
        .filter(|kind| !seen_text.contains(*kind))
        .collect();
    for kind in &uncovered {
        if !listed.contains_key(*kind) {
            failures.push(format!(
                "spelled kind `{kind}` is never seen with text in fixtures and not listed in unreachable_kinds.tsv"
            ));
        }
    }
    for kind in listed.keys() {
        if !spelled.contains(kind) {
            failures.push(format!(
                "unreachable_kinds.tsv: `{kind}` is not a spelled kind of python"
            ));
        } else if !uncovered.contains(&kind) {
            failures.push(format!(
                "unreachable_kinds.tsv: `{kind}` is covered by fixtures: remove its entry"
            ));
        } else {
            // Listed and genuinely uncovered.
        }
    }
    assert!(
        failures.is_empty(),
        "spelled-kind coverage failures:\n{}",
        failures.join("\n")
    );
}

/// Builds the frozen `metadata.tsv` lines for `walk` and `samples` and verifies exact
/// `Answers` / `Elsewhere` / `Absent` catalog relation counts.
fn collect_metadata(walk: &impl WalkEngineServicePort, samples: &[Sample]) -> Vec<String> {
    let mut actual_metadata: Vec<String> = Vec::new();
    let (mut answered, mut elsewhere, mut absent) = (0_usize, 0_usize, 0_usize);
    for &relation in ryo_provider_fixtures::catalog(QuietKit).all() {
        actual_metadata.push(format!(
            "relation\t{relation:?}\t{}\t{}",
            absence_text(
                walk.coverage(relation),
                &mut answered,
                &mut elsewhere,
                &mut absent,
            ),
            expansion_flag(walk.includes_expansions(relation))
        ));
    }
    assert_eq!(
        answered, 52_usize,
        "python walk must answer exactly 52 catalog relations"
    );
    assert_eq!(
        elsewhere, 13_usize,
        "python walk must mark exactly 13 catalog relations Elsewhere (8 manifest + 5 filesystem)"
    );
    assert_eq!(
        absent, 17_usize,
        "python walk must mark exactly 17 catalog relations Absent"
    );
    for decl in walk.named_declarations() {
        actual_metadata.push(format!("named\t{}", <&str>::from(decl.name)));
    }
    actual_metadata.push(format!("skips\t{:?}", walk.skips()));
    actual_metadata.push(format!(
        "configuration\t{:?}",
        walk.configuration_identity()
    ));
    actual_metadata.push(format!("capabilities\t{:?}", walk.capabilities().0));
    actual_metadata.push(format!("unknown-reasons\t{:?}", walk.unknown_reasons()));
    for sample in samples {
        actual_metadata.push(format!(
            "recognizes\t{}\t{}",
            sample.path,
            walk.recognizes(SourcePath::from(sample.path.as_str())) == Recognition::Reads
        ));
    }
    actual_metadata
}

/// Asserts that `expected` and `actual` sorted line lists match exactly (preserving duplicates).
fn compare_frozen_sets(label: &str, mut expected: Vec<String>, mut actual: Vec<String>) {
    expected.sort();
    actual.sort();
    if expected == actual {
        return;
    }
    let exp_set: BTreeSet<String> = expected.iter().cloned().collect();
    let act_set: BTreeSet<String> = actual.iter().cloned().collect();
    let missing: Vec<&str> = exp_set
        .difference(&act_set)
        .take(20_usize)
        .map(String::as_str)
        .collect();
    let extra: Vec<&str> = act_set
        .difference(&exp_set)
        .take(20_usize)
        .map(String::as_str)
        .collect();
    assert_eq!(
        expected,
        actual,
        "frozen mismatch in {label}:\n  expected lines: {}, actual lines: {}\n  missing (first 20):\n    {}\n  extra (first 20):\n    {}",
        expected.len(),
        actual.len(),
        missing.join("\n    "),
        extra.join("\n    "),
    );
}

/// Collected actual digests across every sample in the routes fixture set.
#[derive(Default)]
struct RouteOutputs {
    /// Per-sample relation digests (`rows.digests`).
    rows: Vec<String>,
    /// Per-sample syntax/lexical completeness (`completeness.tsv`).
    completeness: Vec<String>,
    /// Per-sample adapter tree and spelled-word digests (`adapter.digests`).
    adapter: Vec<String>,
}

/// Shared configuration passed to `collect_sample_rows` for each route sample.
struct SampleRowConfig<'a> {
    /// Catalog term text map.
    terms: &'a HashMap<Symbol, &'static str>,
    /// Language unknown-reason vocabulary.
    unknowns: &'a [UnknownName],
    /// Declared `indent-region` named relation, if present.
    indent_region_decl: Option<&'a FileRelation>,
    /// Column kinds for `indent-region`.
    indent_region_kinds: &'a [CellKind],
}

/// Fills and hashes Python's named `indent-region` relation, distinguishing `Err` from empty rows.
fn collect_indent_region_row(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    sample: &Sample,
    config: &SampleRowConfig<'_>,
    key_of: &impl Fn(u32) -> (u32, u32, u16),
) -> Option<(String, usize, String)> {
    let decl = config.indent_region_decl?;
    let mut sink = ColumnSink::default();
    let mut sinks: [&mut ColumnSink; 1] = [&mut sink];
    let req = NamedRequest {
        relations: &[decl],
        words: file.named_words,
    };
    let results = tables_fake::named(facts, req, &mut sinks);
    assert_eq!(
        results.len(),
        1_usize,
        "named relation fill must return one result per requested relation"
    );
    let mut causes = Vec::new();
    match results.first() {
        Some(Ok(FileRows::Complete)) => {}
        Some(Ok(FileRows::Partial(reason))) => {
            causes.push(reason.as_ref().to_owned());
        }
        Some(Err(err)) => {
            return Some((
                "indent-region".to_owned(),
                0_usize,
                format!("refused:{err:?}"),
            ));
        }
        None => {
            return Some((
                "indent-region".to_owned(),
                0_usize,
                "missing-result".to_owned(),
            ));
        }
    }
    let named_ctx = ColumnRenderContext {
        words: file.named_words,
        terms: config.terms,
        shown: &sample.path,
        source: &sample.bytes,
        unknowns: config.unknowns,
    };
    let (row_count, hex) = render_columns(
        config.indent_region_kinds,
        &sink,
        None,
        &named_ctx,
        key_of,
        &causes,
    );
    Some(("indent-region".to_owned(), row_count, hex))
}

/// Fills every answered catalog relation and `indent-region` for one visited route sample.
fn collect_sample_rows(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    sample: &Sample,
    config: &SampleRowConfig<'_>,
) -> Vec<(String, usize, String)> {
    let mut sample_rows = Vec::new();
    let tree = file.tree;
    let codes = FileSummary::from(tree).kinds;
    let key_of = |at: u32| -> (u32, u32, u16) {
        let slot = usize::try_from(at).unwrap_or(usize::MAX);
        let Some(&code) = codes.get(slot) else {
            return (u32::MAX, u32::MAX, u16::MAX);
        };
        let span = Element::from((tree, Position::from(at))).span;
        (u32::from(span.start), u32::from(span.end), u16::from(code))
    };

    for &relation in ryo_provider_fixtures::catalog(QuietKit).all() {
        let col_kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
        let all_cols: Box<[ColumnNumber]> = (0..col_kinds.len())
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let mut sink = ColumnSink::default();
        let answer = tables_fake::fill(
            facts,
            relation,
            &Demand::Columns(ColumnSet(all_cols)),
            file.fact_words,
            &mut sink,
        );
        let mut causes = Vec::new();
        match answer {
            FactAnswer::Refused(_) => continue,
            FactAnswer::Partial(partial) => {
                causes.push(partial.cause.as_ref().to_owned());
            }
            FactAnswer::Answered(_) => {}
        }
        let fact_ctx = ColumnRenderContext {
            words: file.fact_words,
            terms: config.terms,
            shown: &sample.path,
            source: &sample.bytes,
            unknowns: config.unknowns,
        };
        let (row_count, hex) = render_columns(
            col_kinds,
            &sink,
            representative_column(relation),
            &fact_ctx,
            &key_of,
            &causes,
        );
        sample_rows.push((format!("{relation:?}"), row_count, hex));
    }

    if let Some(named_row) = collect_indent_region_row(facts, file, sample, config, &key_of) {
        sample_rows.push(named_row);
    }
    sample_rows
}

/// Walks every `sample` and records its row, completeness, and adapter digests.
fn walk_route_samples(
    walk: &impl WalkEngineServicePort,
    samples: &[Sample],
    terms: &HashMap<Symbol, &'static str>,
) -> RouteOutputs {
    let named_decls: &[FileRelation] = walk.named_declarations();
    let indent_region_decl = named_decls
        .iter()
        .find(|decl| decl.name == NameRef::literal("indent-region"));
    let indent_region_kinds: Vec<CellKind> = indent_region_decl
        .map(|decl| decl.columns.iter().map(|col| col.kind).collect())
        .unwrap_or_default();

    let mut outputs = RouteOutputs::default();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let unknowns = walk.unknown_reasons();

    for sample in samples {
        let mut sample_rows: Vec<(String, usize, String)> = Vec::new();
        let mut sample_completeness: Option<(String, String)> = None;
        let mut sample_adapter: Vec<(String, usize, String)> = Vec::new();

        let walk_request = WalkRequest {
            path: SourcePath::from(sample.path.as_str()),
            file: FileId::from(0_u32),
            source: ByteSlice::from(sample.bytes.as_slice()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let request = VisitRequest {
            request: walk_request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let visited = tables_fake::check_file(
            &mut reader,
            request,
            &mut symbols,
            RouteFile {
                walk,
                sample,
                terms,
                unknowns,
                indent_region_decl,
                indent_region_kinds: &indent_region_kinds,
                sample_completeness: &mut sample_completeness,
                sample_rows: &mut sample_rows,
                sample_adapter: &mut sample_adapter,
            },
        );

        let (syn, lex) = if visited.is_ok() {
            sample_completeness.unwrap_or_else(|| ("refused".to_owned(), "refused".to_owned()))
        } else {
            ("refused".to_owned(), "refused".to_owned())
        };
        outputs
            .completeness
            .push(format!("{}\t{syn:?}\t{lex:?}", sample.path));
        for (rel_name, count, hex) in sample_rows {
            outputs
                .rows
                .push(format!("{}\t{rel_name}\t{count}\t{hex}", sample.path));
        }
        if visited.is_err() {
            outputs
                .adapter
                .push(format!("{}\twords\t0\trefused", sample.path));
        } else {
            for (what, count, hex) in sample_adapter {
                outputs
                    .adapter
                    .push(format!("{}\t{what}\t{count}\t{hex}", sample.path));
            }
        }
    }
    outputs
}

/// Runs the frozen-routes digest and coverage suite.
pub(crate) fn run() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures = manifest_dir.join("tests/fixtures");
    let frozen_dir = manifest_dir.join("tests/frozen");

    let language = super::contract::provider(QuietKit);
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    let Ok(language) = language else {
        return;
    };
    let walk = language.as_ref().walk.as_ref();
    let samples = routes_samples(&fixtures);
    let terms: HashMap<Symbol, &'static str> = ryo_provider_fixtures::terms(QuietKit)
        .declared_terms()
        .map(|term| (term.symbol, <&str>::from(term.text)))
        .collect();

    let outputs = walk_route_samples(walk, &samples, &terms);
    let actual_metadata = collect_metadata(walk, &samples);

    compare_frozen_sets(
        "completeness.tsv",
        frozen_body(&frozen_dir.join("completeness.tsv"), None),
        outputs.completeness,
    );
    compare_frozen_sets(
        "adapter.digests",
        frozen_body(&frozen_dir.join("adapter.digests"), Some(4_usize)),
        outputs.adapter,
    );
    compare_frozen_sets(
        "rows.digests",
        frozen_body(&frozen_dir.join("rows.digests"), Some(4_usize)),
        outputs.rows,
    );
    compare_frozen_sets(
        "metadata.tsv",
        frozen_body(&frozen_dir.join("metadata.tsv"), None),
        actual_metadata,
    );

    check_spelled_coverage(walk, &samples, &fixtures.join("unreachable_kinds.tsv"));
}

/// Replay payloads named input.* silently join the frozen corpus before a single route runs.
#[test]
fn replay_payloads_do_not_change_the_frozen_route_inputs() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut expected = frozen_body(&tests.join("frozen/completeness.tsv"), None)
        .into_iter()
        .map(|row| {
            let Some((name, _)) = row.split_once('\t') else {
                panic!("missing completeness verdict for {row}");
            };
            name.to_owned()
        })
        .collect::<Vec<_>>();
    expected.sort();
    let actual = routes_samples(&tests.join("fixtures"))
        .into_iter()
        .map(|sample| sample.path)
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "reserve input.* for frozen route samples");
}

/// Verify the selected relation output while the provider lends this file.
struct RouteFile<'a, S: WalkEngineServicePort> {
    /// Walk metadata for tree projection.
    walk: &'a S,
    /// Frozen source and path.
    sample: &'a Sample,
    /// Observed terms.
    terms: &'a HashMap<Symbol, &'static str>,
    /// Unknown names from the worker vocabulary.
    unknowns: &'a [UnknownName],
    /// Observed indent region decl.
    indent_region_decl: Option<&'a FileRelation>,
    /// Observed indent region kinds.
    indent_region_kinds: &'a [CellKind],
    /// Observed sample completeness.
    sample_completeness: &'a mut Option<(String, String)>,
    /// Observed sample rows.
    sample_rows: &'a mut Vec<(String, usize, String)>,
    /// Observed sample adapter.
    sample_adapter: &'a mut Vec<(String, usize, String)>,
}
impl<S: WalkEngineServicePort> CheckFile for RouteFile<'_, S> {
    fn inspect(
        self,
        mut file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            walk,
            sample,
            terms,
            unknowns,
            indent_region_decl,
            indent_region_kinds,
            sample_completeness,
            sample_rows,
            sample_adapter,
        } = self;
        let comp = file.completeness;
        *sample_completeness = Some((format!("{:?}", comp.syntax), format!("{:?}", comp.lexical)));
        let row_config = SampleRowConfig {
            terms,
            unknowns,
            indent_region_decl,
            indent_region_kinds,
        };
        *sample_rows = collect_sample_rows(facts, &mut file, sample, &row_config);
        *sample_adapter = adapter_digests(
            walk,
            file.tree,
            file.words,
            file.fields,
            symbols,
            &sample.path,
            &sample.bytes,
        );
    }
}
