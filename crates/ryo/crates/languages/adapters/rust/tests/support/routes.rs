//! Frozen build-139 routes verification for `idiomatic-sh-ryo-rust`:
//! holds the walk's catalog relations, named `mention` relation, completeness, node-table
//! projections, token words, and language metadata against `tests/frozen/`.

use super::contract::{Cell, EmptyProject, QuietKit, all_columns, decode_columns, offset_to_point};
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellKind, Coverage, Expansions, FieldRequest, FileId,
    FileTree, Integer, LanguageConnection, LanguageNaming, NO_SYMBOL, NameText, NamedRequest,
    NoteRequest, Position, Recognition, Relation, RelationNeeds, SourcePath, Symbol,
    SymbolTable as _, SymbolTableService, SymbolText, Symbols, TreeRead as _, VisitRequest,
    WalkRequest,
};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, HashMap};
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

/// Computes the build-139 SHA-256 digest (first 16 bytes lowercase hex) over sorted rendered rows
/// and any partial causes.
fn digest(mut rows: Vec<String>, causes: &[&str]) -> (usize, String) {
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
    let mut hex = String::with_capacity(32);
    for byte in bytes.iter().take(16) {
        let written = write!(hex, "{byte:02x}");
        assert_eq!(written, Ok(()), "writing hex to String cannot fail");
    }
    (count, hex)
}

/// Renders one decoded `Cell` row using build-139's `Want` Debug format.
fn render_row(row: &[Cell]) -> String {
    let wants: Vec<super::contract::Want<'_>> = row.iter().map(Cell::as_want).collect();
    format!("{wants:?}")
}

/// Returns the `(start, end, kind)` key of `position` in `tree`.
fn node_key(tree: &FileTree, pos: u32) -> (u32, u32, u16) {
    let idx = usize::try_from(pos).unwrap_or(usize::MAX);
    if idx >= usize::from(tree.element_count()) {
        return (u32::MAX, u32::MAX, u16::MAX);
    }
    let at = Position::from(pos);
    let span = tree.span_of(at);
    (
        u32::from(span.start),
        u32::from(span.end),
        u16::from(tree.kind_of(at)),
    )
}

/// Replaces `Cell::Node(pos)` cells with hashed `(start, end, kind)` ids, using the minimum class
/// key for class-representative columns (`ExpressionShape` col 1).
fn canonicalize_rows(
    relation: Option<Relation>,
    tree: &FileTree,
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
                let key = node_key(tree, *member);
                let _entry: &mut (u32, u32, u16) = least
                    .entry(*rep)
                    .and_modify(|held| *held = (*held).min(key))
                    .or_insert(key);
            }
        }
    }
    rows.into_iter()
        .map(|row| {
            let mapped: Vec<Cell> = row
                .into_iter()
                .enumerate()
                .map(|(col_idx, cell)| match cell {
                    Cell::Node(pos) => {
                        let key = if rep_col == Some(col_idx) {
                            least
                                .get(&pos)
                                .copied()
                                .unwrap_or_else(|| node_key(tree, pos))
                        } else {
                            node_key(tree, pos)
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

/// Parses a `rows.digests` relation label into either a catalog `Relation` or `"mention"`.
enum TargetRelation {
    /// Catalog relation.
    Catalog(Relation),
    /// Rust's named `mention` relation.
    Mention,
}

/// Looks up a relation name from `tests/frozen/rows.digests`.
fn parse_relation(name: &str) -> Option<TargetRelation> {
    if name == "mention" {
        return Some(TargetRelation::Mention);
    }
    CatalogService
        .all()
        .iter()
        .copied()
        .find(|rel| format!("{rel:?}") == name)
        .map(TargetRelation::Catalog)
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

/// Parses a 4-column `<sample>\t<label>\t<count>\t<hex>` digest file.
fn parse_digest_table(path: &Path) -> Result<DigestTable, String> {
    let text =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let mut table: DigestTable = BTreeMap::new();
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let mut parts = line.split('\t');
        let (Some(sample), Some(label), Some(count_str), Some(hex)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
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
    Ok(table)
}

/// Loads `rows.digests`, `completeness.tsv`, and `adapter.digests` from `frozen_root`.
fn load_frozen_tables(frozen_root: &Path) -> Result<FrozenTables, String> {
    let rows = parse_digest_table(&frozen_root.join("rows.digests"))?;
    let adapter = parse_digest_table(&frozen_root.join("adapter.digests"))?;
    let comp_path = frozen_root.join("completeness.tsv");
    let comp_text = std::fs::read_to_string(&comp_path)
        .map_err(|err| format!("read {}: {err}", comp_path.display()))?;
    let mut completeness: BTreeMap<String, (String, String)> = BTreeMap::new();
    for line in comp_text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let mut parts = line.split('\t');
        let (Some(sample), Some(syntax), Some(lexical)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("malformed completeness.tsv line: {line}"));
        };
        drop(completeness.insert(sample.to_owned(), (syntax.to_owned(), lexical.to_owned())));
    }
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
    tree: &'a FileTree,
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
    let total = usize::from(view.tree.element_count());
    let own = usize::try_from(u32::from(view.tree.own_end()))
        .unwrap_or(total)
        .min(total);
    for (label, want_count, want_hex) in entries {
        if label == "words" {
            let mut spelled = Vec::new();
            for raw in 0..total {
                let sym = view.words.get(raw).copied().unwrap_or(NO_SYMBOL);
                if sym == NO_SYMBOL {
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
            .get(usize::from(u16::from(view.tree.kind_of(pos))))
            .map_or("", |name| <&str>::from(*name))
            .to_owned();
        let sym = view.words.get(raw).copied().unwrap_or(NO_SYMBOL);
        let word_text = if sym == NO_SYMBOL {
            String::new()
        } else {
            match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.bytes), sym) {
                SymbolText::Text(text) => <&str>::from(text).to_owned(),
                SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
            }
        };
        let span = view.tree.span_of(pos);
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
        let parent = view.tree.parent_of(pos);
        if parent == pos {
            continue;
        }
        let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
        if parent_raw >= limit {
            continue;
        }
        let parent_id = key_hash(node_key(view.tree, u32::from(parent)));
        let child_id = key_hash(node_key(view.tree, u32::from(pos)));
        let ordinal = Integer::from(i64::from(u32::from(view.tree.ordinal_of(pos))));
        let field_text = view
            .fields
            .get(usize::from(u16::from(view.tree.field_of(pos))))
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

/// Checks one sample's catalog + named relation digests against `rel_entries`, returning the
/// number of digests verified.
fn check_sample_relations(
    file: &mut ryo_language::NumberedFile<'_>,
    syms: &mut Symbols,
    walk_req: WalkRequest<'_>,
    named: &[&ryo_language::FileRelation],
    mention_kinds: &[CellKind],
    unknowns: &[ryo_language::UnknownName],
    rel_entries: &[DigestEntry],
) -> usize {
    let project = EmptyProject::default();
    let sample_rel = <&str>::from(walk_req.path);
    let bytes = <&[u8]>::from(walk_req.source);
    let mut sink = ColumnSink::default();
    let mut checked = 0_usize;
    for (rel_name, want_count, want_hex) in rel_entries {
        sink.recycle();
        let Some(target) = parse_relation(rel_name) else {
            assert_eq!(
                rel_name, "known-relation",
                "unknown relation {rel_name} in rows.digests"
            );
            continue;
        };
        let (got_count, got_hex) = match target {
            TargetRelation::Catalog(rel) => {
                let kinds = CatalogService.kinds(rel);
                let demand = all_columns(kinds.len());
                let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
                let causes: Vec<&str> = match &answer {
                    ryo_language::FactAnswer::Partial(partial) => {
                        vec![partial.cause.as_ref()]
                    }
                    ryo_language::FactAnswer::Answered(_)
                    | ryo_language::FactAnswer::Refused(_) => Vec::new(),
                };
                let lookup = ryo_language::share(file.fact_words);
                let decoded = decode_columns(&sink, kinds, &lookup, bytes, sample_rel, unknowns);
                let rendered = canonicalize_rows(Some(rel), file.tree, decoded);
                digest(rendered, &causes)
            }
            TargetRelation::Mention => {
                let req = NamedRequest {
                    tree: file.tree,
                    relations: named,
                    request: walk_req,
                    project: &project,
                    words: file.named_words,
                    symbols: syms,
                };
                let answers = file.facts.named(req, &mut [&mut sink]);
                let causes: Vec<&str> = answers
                    .iter()
                    .filter_map(|ans| match ans {
                        Ok(ryo_language::FileRows::Partial(msg)) => Some(msg.as_ref()),
                        Ok(ryo_language::FileRows::Complete) | Err(_) => None,
                    })
                    .collect();
                let lookup = ryo_language::share(file.named_words);
                let decoded =
                    decode_columns(&sink, mention_kinds, &lookup, bytes, sample_rel, unknowns);
                let rendered = canonicalize_rows(None, file.tree, decoded);
                digest(rendered, &causes)
            }
        };
        assert_eq!(
            (got_count, &got_hex),
            (*want_count, want_hex),
            "frozen row digest mismatch for {sample_rel} {rel_name}"
        );
        checked += 1;
    }
    checked
}

/// Verifies every line of `tests/frozen/rows.digests`, `completeness.tsv`, and `adapter.digests`.
fn check_frozen_samples(
    linked: &LanguageConnection,
    fixtures_root: &Path,
    frozen_root: &Path,
) -> Result<(), String> {
    let tables = load_frozen_tables(frozen_root)?;
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let decls = walk.named_declarations();
    let mention_decl = decls
        .first()
        .ok_or_else(|| "rust named_declarations must contain mention".to_owned())?;
    let mention_kinds: Vec<CellKind> = mention_decl.columns.iter().map(|col| col.kind).collect();
    let named = [mention_decl];
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let all_rels = CatalogService.all();

    let mut checked_digests = 0_usize;
    for (sample_rel, rel_entries) in &tables.rows {
        let full = fixtures_root.join(sample_rel);
        let bytes =
            std::fs::read(&full).map_err(|err| format!("read sample {}: {err}", full.display()))?;
        let walk_req = WalkRequest {
            path: SourcePath::from(sample_rel.as_str()),
            file: FileId::from(0_u32),
            source: ByteSlice::from(bytes.as_slice()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        };
        let visit = VisitRequest {
            request: walk_req,
            needs: RelationNeeds(all_rels),
            named: &named,
            project: &project,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |mut file, syms| {
                if let Some((want_syntax, want_lexical)) = tables.completeness.get(sample_rel) {
                    let got_syntax = format!("{:?}", file.completeness.syntax);
                    let got_lexical = format!("{:?}", file.completeness.lexical);
                    assert_eq!(
                        &format!("{got_syntax:?}"),
                        want_syntax,
                        "syntax completeness mismatch for {sample_rel}"
                    );
                    assert_eq!(
                        &format!("{got_lexical:?}"),
                        want_lexical,
                        "lexical completeness mismatch for {sample_rel}"
                    );
                }
                checked_digests += check_sample_relations(
                    &mut file,
                    syms,
                    walk_req,
                    &named,
                    &mention_kinds,
                    unknowns,
                    rel_entries,
                );
                if let Some(adapter_entries) = tables.adapter.get(sample_rel) {
                    let view = AdapterView {
                        sample_rel,
                        tree: file.tree,
                        words: file.words,
                        symbols: syms,
                        kinds: &vocabulary.kinds.0,
                        fields: &file.fields.0,
                        bytes: &bytes,
                    };
                    check_adapter_digests(&view, adapter_entries);
                }
            })
            .map_err(|err| format!("walk of {sample_rel} failed: {err:?}"))?;
    }
    assert_eq!(
        checked_digests, 704,
        "expected all 704 frozen build-139 row digests to be verified"
    );
    Ok(())
}

/// Checks `tests/frozen/metadata.tsv` (skips, configuration, capabilities, unknown reasons,
/// named `mention`, and sample recognition).
fn check_frozen_metadata(linked: &LanguageConnection, frozen_root: &Path) -> Result<(), String> {
    let walk = linked.walk();
    let text = std::fs::read_to_string(frozen_root.join("metadata.tsv"))
        .map_err(|err| format!("read metadata.tsv: {err}"))?;
    for line in text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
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
            Some("relation") => {
                let rel_name = parts.get(1).copied().unwrap_or_default();
                let want_absence = parts.get(2).copied().unwrap_or_default();
                let want_expands = parts.get(3).copied().unwrap_or_default();
                if let Some(TargetRelation::Catalog(rel)) = parse_relation(rel_name) {
                    let got_absence = match walk.coverage(rel) {
                        Coverage::Absent(cause) => format!("Some({cause:?})"),
                        Coverage::Answers | Coverage::Elsewhere => "None".to_owned(),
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
                }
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
                let got = walk.recognizes(SourcePath::from(path), LanguageNaming::Detected)
                    == Recognition::Reads;
                assert_eq!(got, want, "recognition mismatch for {path}");
            }
            _ => {}
        }
    }
    Ok(())
}

/// Runs frozen build-139 routes checks.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked =
        ryo_rust::linked(QuietKit).map_err(|err| format!("ryo_rust::linked failed: {err}"))?;
    let root = Path::new(manifest_dir);
    let fixtures_root = root.join("tests/fixtures");
    let frozen_root = root.join("tests/frozen");
    check_frozen_metadata(&linked, &frozen_root)?;
    check_frozen_samples(&linked, &fixtures_root, &frozen_root)?;
    Ok(())
}
