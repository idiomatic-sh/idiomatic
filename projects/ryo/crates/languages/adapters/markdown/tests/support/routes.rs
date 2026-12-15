//! Frozen build-139 routes verification for `idiomatic-sh-ryo-markdown`:
//! holds the walk's 8 filled catalog relations (136 digests), completeness (17 samples),
//! adapter node-table projections and token words (85 digests), and language metadata (101 lines)
//! against `tests/frozen/`.

use super::contract::{
    Cell, QuietKit, all_columns, decode_columns, load_unreachable_kinds, offset_to_point,
    record_spelled_kinds, verify_spelled_kind_coverage,
};
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Coverage, Expansions, FactAnswer, FieldRequest,
    FileColumns, FileId, Integer, LanguageConnection, LanguageNaming, NameText, NoteRequest,
    Position, Recognition, Relation, SourcePath, Symbol, SymbolTable as _, SymbolTableService,
    SymbolText, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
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
/// any partial causes, and an optional refusal marker.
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

/// Computes the build-139 SHA-256 digest over sorted rendered rows and partial causes.
fn digest(rows: Vec<String>, causes: &[&str]) -> (usize, String) {
    digest_with_refusal(rows, causes, None)
}

/// Renders one decoded `Cell` row using build-139's `Want` Debug format.
fn render_row(row: &[Cell]) -> String {
    let wants: Vec<super::contract::Want<'_>> = row.iter().map(Cell::as_want).collect();
    format!("{wants:?}")
}

/// Returns the `(start, end, kind)` key of `position` in `tree`.
fn node_key(tree: &FileColumns, pos: u32) -> (u32, u32, u16) {
    let idx = usize::try_from(pos).unwrap_or(usize::MAX);
    if idx >= usize::from(ryo_language::FileSummary::from(tree).elements) {
        return (u32::MAX, u32::MAX, u16::MAX);
    }
    let at = Position::from(pos);
    let span = ryo_language::Element::from((tree, at)).span;
    (
        u32::from(span.start),
        u32::from(span.end),
        u16::from(ryo_language::Element::from((tree, at)).kind),
    )
}

/// Replaces `Cell::Node(pos)` cells with hashed `(start, end, kind)` ids.
fn canonicalize_rows(tree: &FileColumns, rows: Vec<Vec<Cell>>) -> Vec<String> {
    rows.into_iter()
        .map(|row| {
            let mapped: Vec<Cell> = row
                .into_iter()
                .map(|cell| match cell {
                    Cell::Node(pos) => Cell::Node(key_hash(node_key(tree, pos))),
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

/// Looks up a catalog relation by its Debug name from `tests/frozen/rows.digests` or `metadata.tsv`.
fn parse_relation(name: &str) -> Option<Relation> {
    CatalogService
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
    assert_eq!(row_lines, 136, "rows.digests must contain exactly 136 rows");
    let (adapter, adapter_lines) = parse_digest_table(&frozen_root.join("adapter.digests"))?;
    assert_eq!(
        adapter_lines, 85,
        "adapter.digests must contain exactly 85 rows"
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
        comp_lines, 17,
        "completeness.tsv must contain exactly 17 samples"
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

/// Renders `SyntaxTree` or `SemanticSyntax` rows up to `limit` in canonical hashed form.
fn render_tree_rows(view: &AdapterView<'_>, limit: usize) -> Vec<String> {
    let mut rendered = Vec::with_capacity(limit);
    for raw in 0..limit {
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let id = key_hash(node_key(view.tree, u32::from(pos)));
        let kind_text = view
            .kinds
            .get(usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).kind,
            )))
            .map_or("", |name| <&str>::from(*name))
            .to_owned();
        let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
        let word_text = if sym == Symbol::NO_SYMBOL {
            String::new()
        } else {
            match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.bytes), sym) {
                SymbolText::Text(text) => <&str>::from(text).to_owned(),
                SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
            }
        };
        let span = ryo_language::Element::from((view.tree, pos)).span;
        rendered.push(render_row(&[
            Cell::Node(id),
            Cell::Name(kind_text),
            Cell::Name(word_text),
            Cell::File(view.sample_rel.to_owned()),
            Cell::Span(
                offset_to_point(view.bytes, span.start),
                offset_to_point(view.bytes, span.end),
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
        let parent = ryo_language::Element::from((view.tree, pos)).parent;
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
            ryo_language::Element::from((view.tree, pos)).ordinal,
        )));
        let field_text = view
            .fields
            .get(usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).field,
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

/// Checks `SyntaxTree`, `SyntaxChild`, `SemanticSyntax`, `SemanticChild`, and `words` digests.
fn check_adapter_digests(view: &AdapterView<'_>, entries: &[(String, usize, String)]) {
    let total = usize::from(ryo_language::FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(
        ryo_language::FileSummary::from(view.tree).own_end,
    ))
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
                let word = match SymbolTableService.text_of(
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
        let limit = if label == "SyntaxTree" || label == "SyntaxChild" {
            own
        } else {
            total
        };
        let rendered = if label == "SyntaxTree" || label == "SemanticSyntax" {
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

/// Checks `tests/frozen/metadata.tsv` against `linked`.
fn check_frozen_metadata(linked: &LanguageConnection, frozen_root: &Path) -> Result<(), String> {
    let walk = linked.walk();
    let meta_path = frozen_root.join("metadata.tsv");
    let text =
        std::fs::read_to_string(&meta_path).map_err(|err| format!("read metadata.tsv: {err}"))?;
    let declared_lines = parse_header_lines(&meta_path, &text)?;
    let mut actual_lines = 0_usize;
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        actual_lines += 1;
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.first().copied() {
            Some("relation") => {
                let rel_name = parts.get(1).copied().unwrap_or_default();
                let want_absence = parts.get(2).copied().unwrap_or_default();
                let want_expands = parts.get(3).copied().unwrap_or_default() == "true";
                // IndentRegion and Mention moved out of the catalog into Python/Rust named relations.
                if rel_name == "IndentRegion" || rel_name == "Mention" {
                    assert_eq!(
                        want_absence, "Some(NoSuchConstruct)",
                        "moved named relation {rel_name} was absent for markdown"
                    );
                    continue;
                }
                let rel = parse_relation(rel_name)
                    .ok_or_else(|| format!("unknown relation `{rel_name}` in metadata.tsv"))?;
                let got_absence = match walk.coverage(rel) {
                    Coverage::Answers | Coverage::Elsewhere => "None".to_owned(),
                    Coverage::Absent(cause) => format!("Some({cause:?})"),
                };
                let got_expands = walk.includes_expansions(rel) == Expansions::Included;
                assert_eq!(
                    got_absence, want_absence,
                    "metadata absence mismatch for {rel:?}"
                );
                assert_eq!(
                    got_expands, want_expands,
                    "metadata expansions mismatch for {rel:?}"
                );
            }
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
                    format!("{:?}", walk.capabilities()),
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
                assert_eq!(got, want, "recognizes mismatch for {path}");
            }
            other => return Err(format!("unexpected metadata.tsv record {other:?}: {line}")),
        }
    }
    assert_eq!(
        actual_lines, declared_lines,
        "metadata.tsv header `# lines: {declared_lines}` mismatch (found {actual_lines})"
    );
    Ok(())
}

/// Verifies every frozen row digest entry for one walked sample file.
fn check_sample_row_digests(
    file: &mut ryo_language::NumberedFile<'_, dyn ryo_language::FactSource + '_>,
    sink: &mut ColumnSink,
    sample_rel: &str,
    bytes: &[u8],
    unknowns: &[ryo_language::UnknownName],
    rel_entries: &[(String, usize, String)],
) -> Result<usize, String> {
    let mut checked = 0_usize;
    for (rel_name, want_count, want_hex) in rel_entries {
        sink.recycle();
        let rel = parse_relation(rel_name).ok_or_else(|| {
            format!("unknown relation `{rel_name}` in rows.digests for {sample_rel}")
        })?;
        let kinds = CatalogService.kinds(rel);
        let demand = all_columns(kinds.len());
        let answer = file.facts.fill(rel, &demand, file.fact_words, sink);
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
        let decoded = decode_columns(sink, kinds, lookup, bytes, sample_rel, unknowns);
        let rendered = canonicalize_rows(file.tree, decoded);
        let (got_count, got_hex) = digest_with_refusal(rendered, &causes, refused.as_deref());
        assert_eq!(
            (got_count, &got_hex),
            (*want_count, want_hex),
            "frozen row digest mismatch for {sample_rel} {rel_name}"
        );
        checked += 1;
    }
    Ok(checked)
}

/// Runs the complete frozen routes verification for Markdown.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = super::contract::provider(QuietKit)
        .map_err(|err| format!("ryo_markdown::factory::new failed: {err}"))?;
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let frozen_root = Path::new(manifest_dir).join("tests/frozen");
    let tables = load_frozen_tables(&frozen_root)?;
    check_frozen_metadata(&linked, &frozen_root)?;

    let walk = linked.walk();
    let vocab = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let mut seen_spelled = BTreeSet::new();

    let mut digests_checked = 0_usize;
    let mut adapter_checked = 0_usize;
    let mut completeness_checked = 0_usize;

    for (sample_rel, rel_entries) in &tables.rows {
        let sample_path = fixtures_root.join(sample_rel);
        let bytes = std::fs::read(&sample_path)
            .map_err(|err| format!("read {}: {err}", sample_path.display()))?;
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(sample_rel.as_str()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes.as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let want_comp = tables
            .completeness
            .get(sample_rel)
            .ok_or_else(|| format!("missing completeness.tsv entry for {sample_rel}"))?;
        let want_adapter = tables
            .adapter
            .get(sample_rel)
            .ok_or_else(|| format!("missing adapter.digests entry for {sample_rel}"))?;

        let mut visited = false;
        let mut row_error: Option<String> = None;
        reader
            .visit(visit, &mut symbols, &mut |mut file, syms| {
                visited = true;
                record_spelled_kinds(&linked, file.tree, &mut seen_spelled);

                let comp = file.facts.completeness();
                assert_eq!(
                    (
                        format!("\"{:?}\"", comp.syntax),
                        format!("\"{:?}\"", comp.lexical)
                    ),
                    (want_comp.0.clone(), want_comp.1.clone()),
                    "completeness mismatch for {sample_rel}"
                );
                completeness_checked += 1;

                let view = AdapterView {
                    sample_rel,
                    tree: file.tree,
                    words: file.words,
                    symbols: syms,
                    kinds: &vocab.kinds.0,
                    fields: &vocab.fields.0,
                    bytes: &bytes,
                };
                check_adapter_digests(&view, want_adapter);
                adapter_checked += want_adapter.len();

                match check_sample_row_digests(
                    &mut file,
                    &mut sink,
                    sample_rel,
                    &bytes,
                    unknowns,
                    rel_entries,
                ) {
                    Ok(count) => digests_checked += count,
                    Err(err) => row_error = Some(err),
                }
            })
            .map_err(|err| format!("routes walk failed for {sample_rel}: {err:?}"))?;
        if let Some(err) = row_error {
            return Err(err);
        }
        assert!(visited, "routes callback did not run for {sample_rel}");
    }

    assert_eq!(digests_checked, 136, "expected 136 frozen row digests");
    assert_eq!(adapter_checked, 85, "expected 85 frozen adapter digests");
    assert_eq!(
        completeness_checked, 17,
        "expected 17 frozen completeness rows"
    );
    let exempt = load_unreachable_kinds(&fixtures_root)?;
    verify_spelled_kind_coverage(&linked, &seen_spelled, &exempt);
    Ok(())
}
