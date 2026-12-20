//! Frozen build-139 routes verification for `idiomatic-sh-ryo-typescript`:
//! holds the walk's catalog relations, completeness, node-table projections,
//! token words, and language metadata against `tests/frozen/`.
use super::contract;
use super::contract::{QuietKit, Want};
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::tables_fake::{self as reading, Cell};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;

use ryo_language::CatalogServicePort as _;
use ryo_language::CellKind;

use ryo_language::CellsServicePort as _;
use ryo_language::Element;
use ryo_language::Expansions;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;

use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

/// Canonical hashed node id matching build-139 `frozen.rs::key_hash`.
fn key_hash(key: (u32, u32, u16)) -> u32 {
    let mut hasher = Sha256::new();
    hasher.update(key.0.to_le_bytes());
    hasher.update(key.1.to_le_bytes());
    hasher.update(key.2.to_le_bytes());
    let bytes = hasher.finalize();
    let first_four = [
        bytes.first().copied().unwrap_or_default(),
        bytes.get(1).copied().unwrap_or_default(),
        bytes.get(2).copied().unwrap_or_default(),
        bytes.get(3).copied().unwrap_or_default(),
    ];
    u32::from_le_bytes(first_four)
}

/// Computes the build-139 SHA-256 digest (first 16 bytes lowercase hex) over sorted rendered rows,
/// any partial causes, and an optional refusal marker so a refused answer can never collide with
/// an empty answered relation.
fn digest_with_refusal(
    mut rows: Vec<String>,
    causes: &[&str],
    refused: Option<&str>,
) -> (usize, String) {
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
    if let Some(reason) = refused {
        hasher.update(b"refused: ");
        hasher.update(reason.as_bytes());
        hasher.update(b"\n");
    }
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for byte in bytes.iter().take(16) {
        let written = write!(hex, "{byte:02x}");
        assert_eq!(written, Ok(()), "writing hex to String cannot fail");
    }
    (count, hex)
}

/// Computes the build-139 SHA-256 digest (first 16 bytes lowercase hex) over sorted rendered rows
/// and any partial causes.
fn digest(rows: Vec<String>, causes: &[&str]) -> (usize, String) {
    digest_with_refusal(rows, causes, None)
}

/// Renders one decoded `Cell` row using build-139's `Want` Debug format.
fn render_row(row: &[Cell]) -> String {
    let wants: Vec<Want<'_>> = row.iter().map(Cell::as_want).collect();
    format!("{wants:?}")
}

/// Returns the `(start, end, kind)` key of `position` in `tree` or synthetic `pattern_keys`.
fn node_key_with_patterns(
    tree: &FileColumns,
    pattern_keys: &HashMap<u32, (u32, u32, u16)>,
    pos: u32,
) -> (u32, u32, u16) {
    let idx = usize::try_from(pos).unwrap_or(usize::MAX);
    if idx >= usize::from(FileSummary::from(tree).elements) {
        return pattern_keys
            .get(&pos)
            .copied()
            .unwrap_or((u32::MAX, u32::MAX, u16::MAX));
    }
    let at = Position::from(pos);
    let span = Element::from((tree, at)).span;
    (
        u32::from(span.start),
        u32::from(span.end),
        u16::from(Element::from((tree, at)).kind),
    )
}

/// Returns the `(start, end, kind)` key of `position` in `tree`.
fn node_key(tree: &FileColumns, pos: u32) -> (u32, u32, u16) {
    let idx = usize::try_from(pos).unwrap_or(usize::MAX);
    if idx >= usize::from(FileSummary::from(tree).elements) {
        return (u32::MAX, u32::MAX, u16::MAX);
    }
    let at = Position::from(pos);
    let span = Element::from((tree, at)).span;
    (
        u32::from(span.start),
        u32::from(span.end),
        u16::from(Element::from((tree, at)).kind),
    )
}

/// Replaces `Cell::Node(pos)` cells with hashed `(start, end, kind)` ids, using the minimum class
/// key for class-representative columns (`ExpressionShape` col 1).
fn canonicalize_rows(
    relation: Option<Relation>,
    tree: &FileColumns,
    pattern_keys: &HashMap<u32, (u32, u32, u16)>,
    rows: Vec<Vec<Cell>>,
) -> Vec<String> {
    let rep_col = match relation {
        Some(Relation::ExpressionShape | Relation::ConstantKey) => Some(1_usize),
        _ => None,
    };
    let mut least: HashMap<u32, (u32, u32, u16)> = HashMap::new();
    if let Some(col) = rep_col {
        for row in &rows {
            if let (Some(Cell::Node(member)), Some(Cell::Node(rep))) = (row.first(), row.get(col)) {
                let key = node_key_with_patterns(tree, pattern_keys, *member);
                let _entry: &mut (u32, u32, u16) = least
                    .entry(*rep)
                    .and_modify(|held| *held = (*held).min(key))
                    .or_insert(key);
            }
        }
    }
    rows.into_iter()
        .map(|row| {
            let mapped: Vec<Cell> =
                row.into_iter()
                    .enumerate()
                    .map(|(col_idx, cell)| match cell {
                        Cell::Node(pos) => {
                            let key = if rep_col == Some(col_idx) {
                                least.get(&pos).copied().unwrap_or_else(|| {
                                    node_key_with_patterns(tree, pattern_keys, pos)
                                })
                            } else {
                                node_key_with_patterns(tree, pattern_keys, pos)
                            };
                            Cell::Node(key_hash(key))
                        }
                        Cell::Unlocated
                        | Cell::Name(_)
                        | Cell::Unknown(_)
                        | Cell::File(_)
                        | Cell::Span(_, _)
                        | Cell::Number(_)
                        | Cell::Flag(_) => cell,
                    })
                    .collect();
            render_row(&mapped)
        })
        .collect()
}

/// Looks up a catalog relation name from `tests/frozen/rows.digests`.
fn parse_relation(name: &str) -> Option<Relation> {
    ryo_provider_fixtures::catalog(QuietKit)
        .all()
        .iter()
        .copied()
        .find(|rel| format!("{rel:?}") == name)
}

/// One frozen digest row: `(relation_or_label, row_count, hex_digest)`.
type DigestEntry = (String, usize, String);

/// Per-sample map of frozen digest entries.
type DigestTable = BTreeMap<String, Vec<DigestEntry>>;

/// Parsed frozen sample tables loaded from `tests/frozen/`.
struct FrozenTables {
    /// Per-sample expected relation row counts and digests.
    rows: DigestTable,
    /// Per-sample expected syntax and lexical completeness strings.
    completeness: BTreeMap<String, (String, String)>,
    /// Per-sample expected adapter relation and words digests.
    adapter: DigestTable,
}

/// Parses the `# lines: N` header comment in a frozen table file and returns `N`.
fn parse_header_lines(path: &Path, text: &str) -> Result<usize, String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# lines: ") {
            return rest
                .trim()
                .parse::<usize>()
                .map_err(|err| format!("bad `# lines:` header in {}: {err}", path.display()));
        }
    }
    Err(format!("missing `# lines: N` header in {}", path.display()))
}

/// Parses a 4-column `<sample>\t<label>\t<count>\t<hex>` digest file and verifies its `# lines: N` header.
fn parse_digest_table(path: &Path) -> Result<(DigestTable, usize), String> {
    let text =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let declared_lines = parse_header_lines(path, &text)?;
    let mut table: DigestTable = BTreeMap::new();
    let mut actual_lines = 0_usize;
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        actual_lines += 1;
        let mut parts = line.split('\t');
        let (Some(sample), Some(label), Some(count_str), Some(hex), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(format!(
                "malformed digest line in {}: {line}",
                path.display()
            ));
        };
        let count: usize = count_str
            .parse()
            .map_err(|err| format!("bad count in {line}: {err}"))?;
        table
            .entry(sample.to_owned())
            .or_default()
            .push((label.to_owned(), count, hex.to_owned()));
    }
    assert_eq!(
        actual_lines,
        declared_lines,
        "header `# lines: {declared_lines}` mismatch in {} (found {actual_lines} data lines)",
        path.display()
    );
    Ok((table, actual_lines))
}

/// Loads `rows.digests`, `completeness.tsv`, and `adapter.digests` from `frozen_root`.
fn load_frozen_tables(frozen_root: &Path) -> Result<FrozenTables, String> {
    let (rows, row_lines) = parse_digest_table(&frozen_root.join("rows.digests"))?;
    assert_eq!(
        row_lines, 1364,
        "rows.digests must contain exactly 1364 rows"
    );
    let (adapter, adapter_lines) = parse_digest_table(&frozen_root.join("adapter.digests"))?;
    assert_eq!(
        adapter_lines, 220,
        "adapter.digests must contain exactly 220 rows"
    );
    let comp_path = frozen_root.join("completeness.tsv");
    let comp_text = std::fs::read_to_string(&comp_path)
        .map_err(|err| format!("read {}: {err}", comp_path.display()))?;
    let declared_comp = parse_header_lines(&comp_path, &comp_text)?;
    let mut completeness: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut comp_lines = 0_usize;
    for line in comp_text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        comp_lines += 1;
        let mut parts = line.split('\t');
        let (Some(sample), Some(syntax), Some(lexical), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("malformed completeness.tsv line: {line}"));
        };
        assert!(
            completeness
                .insert(sample.to_owned(), (syntax.to_owned(), lexical.to_owned()))
                .is_none(),
            "duplicate completeness.tsv entry for {sample}"
        );
    }
    assert_eq!(
        comp_lines, declared_comp,
        "completeness.tsv header `# lines: {declared_comp}` mismatch (found {comp_lines})"
    );
    assert_eq!(
        comp_lines, 44,
        "completeness.tsv must contain exactly 44 samples"
    );
    Ok(FrozenTables {
        rows,
        completeness,
        adapter,
    })
}

/// Borrowed context for adapter digest verification.
struct AdapterView<'a> {
    /// Sample path relative to `tests/fixtures/`.
    sample_rel: &'a str,
    /// Finished syntax tree.
    tree: &'a FileColumns,
    /// Numbered token words slice.
    words: &'a [Symbol],
    /// Symbol arena for token spellings.
    symbols: &'a Symbols,
    /// Grammar kind names.
    kinds: &'a [NameText<'static>],
    /// Grammar field names.
    fields: &'a [NameText<'static>],
    /// Raw file bytes.
    bytes: &'a [u8],
}

/// Checks `SyntaxTree`, `SyntaxChild`, `SemanticSyntax`, `SemanticChild`, and `words` digests.
fn check_adapter_digests(view: &AdapterView<'_>, entries: &[(String, usize, String)]) {
    let total = usize::from(FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(FileSummary::from(view.tree).own_end))
        .unwrap_or(total)
        .min(total);
    for (label, want_count, want_hex) in entries {
        if label == "words" {
            let mut spelled = Vec::new();
            for raw in 0..total {
                let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
                if sym == Symbol::NO_SYMBOL {
                    continue;
                }
                let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
                let key = node_key(view.tree, u32::from(pos));
                let word = match super::wiring::table(QuietKit).text_of(
                    view.symbols,
                    ByteSlice::from(view.bytes),
                    sym,
                ) {
                    SymbolText::Text(text) => Some(<&str>::from(text).to_owned()),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => None,
                };
                spelled.push(format!("{key:?} {word:?}"));
            }
            let (count, hex) = digest(spelled, &[]);
            let got = format!("{count}:{hex}");
            assert_eq!(
                &got, want_hex,
                "frozen words digest mismatch for {}",
                view.sample_rel
            );
            continue;
        }
        // In TypeScript, embedded segments hold regex patterns (`pattern_syntax`/`pattern_child`),
        // not semantic expansions of the host tree, so `SemanticSyntax`/`SemanticChild` match `own`.
        let limit = own;
        let is_tree = label == "SyntaxTree" || label == "SemanticSyntax";
        let rendered = if is_tree {
            render_tree_rows(view, limit)
        } else {
            render_child_rows(view, limit)
        };
        let (count, hex) = digest(rendered, &[]);
        assert_eq!(
            (count, &hex),
            (*want_count, want_hex),
            "frozen adapter digest mismatch for {} {label}",
            view.sample_rel
        );
    }
}

/// Renders `SyntaxTree` or `SemanticSyntax` rows up to `limit` in canonical hashed form.
fn render_tree_rows(view: &AdapterView<'_>, limit: usize) -> Vec<String> {
    let mut rendered = Vec::with_capacity(limit);
    for raw in 0..limit {
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let id = key_hash(node_key(view.tree, u32::from(pos)));
        let kind_text = view
            .kinds
            .get(usize::from(u16::from(Element::from((view.tree, pos)).kind)))
            .map_or("", |name| <&str>::from(*name))
            .to_owned();
        let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
        let word_text = if sym == Symbol::NO_SYMBOL {
            String::new()
        } else {
            match super::wiring::table(QuietKit).text_of(
                view.symbols,
                ByteSlice::from(view.bytes),
                sym,
            ) {
                SymbolText::Text(text) => <&str>::from(text).to_owned(),
                SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
            }
        };
        let span = Element::from((view.tree, pos)).span;
        rendered.push(render_row(&[
            Cell::Node(id),
            Cell::Name(kind_text),
            Cell::Name(word_text),
            Cell::File(view.sample_rel.to_owned()),
            Cell::Span(
                reading::offset_to_point(view.bytes, span.start),
                reading::offset_to_point(view.bytes, span.end),
            ),
        ]));
    }
    rendered
}

/// Renders `SyntaxChild` or `SemanticChild` rows up to `limit` in canonical hashed form.
fn render_child_rows(view: &AdapterView<'_>, limit: usize) -> Vec<String> {
    let mut rendered = Vec::with_capacity(limit);
    for raw in 0..limit {
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let parent = Element::from((view.tree, pos)).parent;
        if parent == pos {
            continue;
        }
        let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
        if parent_raw >= limit {
            continue;
        }
        let parent_id = key_hash(node_key(view.tree, u32::from(parent)));
        let child_id = key_hash(node_key(view.tree, u32::from(pos)));
        let ordinal = Integer::from(i64::from(u32::from(
            Element::from((view.tree, pos)).ordinal,
        )));
        let field_text = view
            .fields
            .get(usize::from(u16::from(
                Element::from((view.tree, pos)).field,
            )))
            .map_or("none", |name| <&str>::from(*name))
            .to_owned();
        rendered.push(render_row(&[
            Cell::Node(parent_id),
            Cell::Node(child_id),
            Cell::Number(ordinal),
            Cell::Name(field_text),
            Cell::File(view.sample_rel.to_owned()),
        ]));
    }
    rendered
}

/// Extracts synthetic pattern node `(start, end, kind)` keys from `PatternSyntax` so canonical
/// digest hashing resolves synthetic pattern positions identically to embedded tree positions.
fn collect_pattern_keys(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    vocab_kinds: &[NameText<'static>],
) -> HashMap<u32, (u32, u32, u16)> {
    let mut map = HashMap::new();
    let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(Relation::PatternSyntax);
    let demand = contract::all_columns(kinds.len());
    let mut sink = ColumnSink::default();
    let answer = super::tables_fake::fill(
        facts,
        Relation::PatternSyntax,
        &demand,
        file.fact_words,
        &mut sink,
    );
    if !matches!(answer, FactAnswer::Answered(_)) {
        return map;
    }
    let lookup = &*file.fact_words;
    let (Some(id_col), Some(kind_col), Some(span_col)) = (
        sink.columns.first(),
        sink.columns.get(2),
        sink.columns.get(6),
    ) else {
        return map;
    };
    for ((&id_word, &kind_word), &span_word) in
        id_col.iter().zip(kind_col.iter()).zip(span_col.iter())
    {
        let pos = u32::from(
            ryo_provider_fixtures::cells(QuietKit).node_position(NodeId::from(u64::from(id_word))),
        );
        let sym = u32::try_from(u64::from(kind_word)).unwrap_or(u32::MAX);
        let kind_text =
            std::str::from_utf8(<&[u8]>::from(TextBytes::from(&lookup[TextId::from(sym)])))
                .unwrap_or_default();
        let kind_code = vocab_kinds
            .iter()
            .position(|name| <&str>::from(*name) == kind_text)
            .and_then(|idx| u16::try_from(idx).ok())
            .unwrap_or(u16::MAX);
        let Value::Span(span) =
            ryo_provider_fixtures::cells(QuietKit).decode(CellKind::Span, span_word)
        else {
            continue;
        };
        let _prev = map.insert(pos, (u32::from(span.start), u32::from(span.end), kind_code));
    }
    map
}

/// Checks one sample's catalog relation digests against `rel_entries`, returning the
/// number of digests verified.
fn check_sample_relations(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    walk_req: WalkRequest<'_>,
    vocab_kinds: &[NameText<'static>],
    unknowns: &[UnknownName],
    rel_entries: &[DigestEntry],
) -> usize {
    let sample_rel = <&str>::from(walk_req.path);
    let bytes = <&[u8]>::from(walk_req.source);
    let pattern_keys = collect_pattern_keys(facts, file, vocab_kinds);
    let mut sink = ColumnSink::default();
    let mut checked = 0_usize;
    for (rel_name, want_count, want_hex) in rel_entries {
        sink.recycle();
        let rel = parse_relation(rel_name);
        assert!(
            rel.is_some(),
            "unknown relation `{rel_name}` in rows.digests for {sample_rel}"
        );
        let Some(rel) = rel else {
            continue;
        };
        let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(rel);
        let demand = contract::all_columns(kinds.len());
        let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, &mut sink);
        let (causes, refused): (Vec<&str>, Option<String>) = match &answer {
            FactAnswer::Partial(partial) => (vec![partial.cause.as_ref()], None),
            FactAnswer::Answered(_) => (Vec::new(), None),
            FactAnswer::Refused(cause) => (Vec::new(), Some(format!("{cause:?}"))),
        };
        assert!(
            refused.is_none(),
            "frozen route relation {sample_rel} {rel_name} unexpectedly refused: {refused:?}"
        );
        let lookup = &*file.fact_words;
        let decoded = reading::reading(&sink.columns, kinds, lookup, bytes, sample_rel, unknowns);
        let rendered = canonicalize_rows(Some(rel), file.tree, &pattern_keys, decoded);
        let (got_count, got_hex) = digest_with_refusal(rendered, &causes, refused.as_deref());
        assert_eq!(
            (got_count, &got_hex),
            (*want_count, want_hex),
            "frozen row digest mismatch for {sample_rel} {rel_name}"
        );
        checked += 1;
    }
    checked
}

/// Shared immutable configuration while checking every frozen sample.
struct SampleCheckEnv<'a> {
    /// Vocabulary syntax kind names indexed by `SyntaxKind` bits.
    kinds: &'a [NameText<'static>],
    /// Walk unknown reason names.
    unknowns: &'a [UnknownName],
}

/// Counts of frozen entries verified while checking samples.
#[derive(Default)]
struct SampleCounts {
    /// Total relation row digests verified.
    digests: usize,
    /// Total completeness rows verified.
    completeness: usize,
    /// Total adapter digests verified.
    adapter: usize,
}

/// Inputs for checking one frozen sample file against its frozen expectations.
struct FrozenSampleInput<'a> {
    /// Sample path relative to `tests/fixtures/`.
    sample_rel: &'a str,
    /// Raw file bytes.
    bytes: &'a [u8],
    /// Expected row digests per relation.
    rel_entries: &'a [DigestEntry],
    /// Expected `(syntax, lexical)` completeness strings.
    completeness: &'a (String, String),
    /// Expected adapter digests (`SyntaxTree`, `SyntaxChild`, `SemanticSyntax`, `SemanticChild`, `words`).
    adapter_entries: &'a [DigestEntry],
}

/// Verifies one frozen sample's completeness, row digests, adapter digests, and spelled kinds.
fn check_one_frozen_sample<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    env: &SampleCheckEnv<'_>,
    sample: &FrozenSampleInput<'_>,
    counts: &mut SampleCounts,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String>
where
    R: NumberedReader,
{
    let walk_req = WalkRequest {
        path: SourcePath::from(sample.sample_rel),
        file: FileId::from(0_u32),
        source: ByteSlice::from(sample.bytes),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Wanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        FrozenFile {
            env,
            sample,
            counts,
            seen_spelled,
            walk_req,
        },
    )
    .map_err(|err| format!("walk of {} failed: {err:?}", sample.sample_rel))
}

/// Verifies every line of `tests/frozen/rows.digests`, `completeness.tsv`, and `adapter.digests`.
fn check_frozen_samples(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures_root: &Path,
    frozen_root: &Path,
) -> Result<(), String> {
    let tables = load_frozen_tables(frozen_root)?;
    let walk = linked.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let env = SampleCheckEnv {
        kinds: &vocabulary.kinds.0,
        unknowns: walk.unknown_reasons(),
    };
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut counts = SampleCounts::default();
    let mut seen_spelled = BTreeSet::new();
    for (sample_rel, rel_entries) in &tables.rows {
        let full = fixtures_root.join(sample_rel);
        let bytes =
            std::fs::read(&full).map_err(|err| format!("read sample {}: {err}", full.display()))?;
        let completeness = tables
            .completeness
            .get(sample_rel)
            .ok_or_else(|| format!("missing completeness.tsv entry for {sample_rel}"))?;
        let adapter_entries = tables
            .adapter
            .get(sample_rel)
            .ok_or_else(|| format!("missing adapter.digests entries for {sample_rel}"))?;
        let sample = FrozenSampleInput {
            sample_rel,
            bytes: &bytes,
            rel_entries,
            completeness,
            adapter_entries,
        };
        check_one_frozen_sample(
            &mut reader,
            &mut symbols,
            &env,
            &sample,
            &mut counts,
            &mut seen_spelled,
        )?;
    }
    assert_eq!(
        counts.digests, 1364,
        "expected all 1364 frozen row digests to be verified"
    );
    assert_eq!(
        counts.completeness,
        tables.completeness.len(),
        "every completeness.tsv entry must be verified"
    );
    assert_eq!(
        counts.adapter, 220,
        "expected all 220 frozen adapter digests to be verified"
    );
    let unreachable = contract::load_unreachable_kinds(fixtures_root)?;
    contract::verify_spelled_kind_coverage(linked, &seen_spelled, &unreachable)?;
    Ok(())
}

/// Counts of relation coverage verdicts seen in `tests/frozen/metadata.tsv`.
#[derive(Default)]
struct MetadataCoverageCounts {
    /// Relations with `Coverage::Answers`.
    answered: usize,
    /// Relations with `Coverage::Elsewhere`.
    elsewhere: usize,
    /// Relations with `Coverage::Absent(_)`.
    absent: usize,
}

/// Checks one `relation` line from `tests/frozen/metadata.tsv` and updates `counts`.
fn check_metadata_relation(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    parts: &[&str],
    line: &str,
    counts: &mut MetadataCoverageCounts,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let rel_name = parts.get(1).copied().unwrap_or_default();
    let want_absence = parts.get(2).copied().unwrap_or_default();
    let want_expands = parts.get(3).copied().unwrap_or_default();
    if matches!(rel_name, "IndentRegion" | "Mention") {
        // Build-139 catalog relations moved to language-specific named relations in v2 (Decision 6).
        assert_eq!(
            want_absence, "Some(NoSuchConstruct)",
            "retired {rel_name} metadata absence mismatch"
        );
        assert_eq!(
            want_expands, "false",
            "retired {rel_name} metadata expansions mismatch"
        );
        return Ok(());
    }
    let rel = parse_relation(rel_name)
        .ok_or_else(|| format!("unknown relation `{rel_name}` in metadata.tsv: {line}"))?;
    let got_absence = match walk.coverage(rel) {
        Coverage::Absent(cause) => {
            counts.absent += 1;
            format!("Some({cause:?})")
        }
        Coverage::Answers => {
            counts.answered += 1;
            "None".to_owned()
        }
        Coverage::Elsewhere => {
            counts.elsewhere += 1;
            "None".to_owned()
        }
    };
    let got_expands = match walk.includes_expansions(rel) {
        Expansions::Included => "true",
        Expansions::Excluded => "false",
    };
    assert_eq!(
        got_absence, want_absence,
        "metadata absence mismatch for {rel:?}"
    );
    assert_eq!(
        got_expands, want_expands,
        "metadata expansions mismatch for {rel:?}"
    );
    Ok(())
}

/// Checks `tests/frozen/metadata.tsv` (skips, configuration, capabilities, unknown reasons,
/// named `mention`, and sample recognition).
fn check_frozen_metadata(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    frozen_root: &Path,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let meta_path = frozen_root.join("metadata.tsv");
    let text =
        std::fs::read_to_string(&meta_path).map_err(|err| format!("read metadata.tsv: {err}"))?;
    let declared_lines = parse_header_lines(&meta_path, &text)?;
    let mut actual_lines = 0_usize;
    let mut counts = MetadataCoverageCounts::default();
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        actual_lines += 1;
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.first().copied() {
            Some("named") => {
                let name = parts.get(1).copied().unwrap_or_default();
                assert!(
                    walk.named_declarations()
                        .iter()
                        .any(|decl| <&str>::from(decl.name) == name),
                    "named declaration {name} missing from walk.named_declarations()"
                );
            }
            Some("relation") => check_metadata_relation(linked, &parts, line, &mut counts)?,
            Some("skips") => {
                let want = parts.get(1).copied().unwrap_or_default();
                assert_eq!(format!("{:?}", walk.skips()), want, "skips mismatch");
            }
            Some("configuration") => {
                let want = parts.get(1).copied().unwrap_or_default();
                assert_eq!(
                    format!("{:?}", walk.configuration_identity()),
                    want,
                    "configuration identity mismatch"
                );
            }
            Some("capabilities") => {
                let want = parts.get(1).copied().unwrap_or_default();
                assert_eq!(
                    format!("{:?}", walk.capabilities().0),
                    want,
                    "capabilities mismatch"
                );
            }
            Some("unknown-reasons") => {
                let want = parts.get(1).copied().unwrap_or_default();
                assert_eq!(
                    format!("{:?}", walk.unknown_reasons()),
                    want,
                    "unknown reasons mismatch"
                );
            }
            Some("recognizes") => {
                let path = parts.get(1).copied().unwrap_or_default();
                let want = parts.get(2).copied().unwrap_or_default() == "true";
                let got = walk.recognizes(SourcePath::from(path)) == Recognition::Reads;
                assert_eq!(got, want, "recognition mismatch for {path}");
            }
            other => {
                return Err(format!(
                    "unknown metadata.tsv key {other:?} in line: {line}"
                ));
            }
        }
    }
    assert_eq!(
        actual_lines, declared_lines,
        "metadata.tsv header `# lines: {declared_lines}` mismatch (found {actual_lines})"
    );
    assert_eq!(
        counts.answered, 35,
        "typescript walk must answer exactly 35 catalog relations in metadata.tsv"
    );
    assert_eq!(
        counts.elsewhere, 12,
        "typescript walk must mark exactly 12 build-139 Elsewhere catalog relations in metadata.tsv"
    );
    assert_eq!(
        walk.coverage(Relation::FilesystemLine),
        Coverage::Elsewhere,
        "FilesystemLine (added after build 139) must be Elsewhere"
    );
    for post_139 in [
        Relation::DocumentLink,
        Relation::ImplBlock,
        Relation::TypeBound,
    ] {
        assert_eq!(
            walk.coverage(post_139),
            Coverage::Absent(ryo_language::AbsenceCause::NotYetRead),
            "{post_139:?} (added after build 139) must be Absent(NotYetRead)"
        );
    }
    assert_eq!(
        counts.answered + counts.elsewhere + counts.absent + 4,
        ryo_provider_fixtures::catalog(QuietKit).all().len(),
        "metadata.tsv plus the 4 post-139 relations must cover every catalog relation"
    );
    Ok(())
}

/// Runs frozen build-139 routes checks.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    // Negative control: a Refused answer must never hash identically to an empty answer.
    let empty_digest = digest(Vec::new(), &[]);
    let refused_digest = digest_with_refusal(Vec::new(), &[], Some("NotYetRead"));
    assert_ne!(
        empty_digest, refused_digest,
        "Refused digest must be distinct from empty Answered digest"
    );
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
    let root = Path::new(manifest_dir);
    let fixtures_root = root.join("tests/fixtures");
    let frozen_root = root.join("tests/frozen");
    check_frozen_metadata(&linked, &frozen_root)?;
    check_frozen_samples(&linked, &fixtures_root, &frozen_root)?;
    Ok(())
}

/// Inspect one accepted file and its selected relation readers.
struct FrozenFile<'a> {
    /// Oracle and vocabulary for the frozen sample.
    env: &'a SampleCheckEnv<'a>,
    /// Captured source and expected results.
    sample: &'a FrozenSampleInput<'a>,
    /// Counters collected during this visit.
    counts: &'a mut SampleCounts,
    /// Grammar names encountered across all inputs.
    seen_spelled: &'a mut BTreeSet<String>,
    /// Path, bytes and field selection for this visit.
    walk_req: WalkRequest<'a>,
}
impl CheckFile for FrozenFile<'_> {
    fn inspect(
        self,
        mut file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            env,
            sample,
            counts,
            seen_spelled,
            walk_req,
        } = self;
        let (want_syntax, want_lexical) = sample.completeness;
        let got_syntax = format!("{:?}", file.completeness.syntax);
        let got_lexical = format!("{:?}", file.completeness.lexical);
        assert_eq!(
            &format!("{got_syntax:?}"),
            want_syntax,
            "syntax completeness mismatch for {}",
            sample.sample_rel
        );
        assert_eq!(
            &format!("{got_lexical:?}"),
            want_lexical,
            "lexical completeness mismatch for {}",
            sample.sample_rel
        );
        counts.completeness += 1;
        counts.digests += check_sample_relations(
            facts,
            &mut file,
            walk_req,
            env.kinds,
            env.unknowns,
            sample.rel_entries,
        );
        contract::record_spelled_kinds(file.tree, file.words, env.kinds, seen_spelled);
        let view = AdapterView {
            sample_rel: sample.sample_rel,
            tree: file.tree,
            words: file.words,
            symbols,
            kinds: env.kinds,
            fields: &file.fields.0,
            bytes: sample.bytes,
        };
        check_adapter_digests(&view, sample.adapter_entries);
        counts.adapter += sample.adapter_entries.len();
    }
}
