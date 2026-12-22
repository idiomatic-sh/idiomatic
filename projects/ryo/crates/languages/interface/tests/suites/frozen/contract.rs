//! Frozen-sample, digest-diff, named-corpus, and relation-folder contract tests (`tests.tsv:76-78, 102-103`).
use crate::author_fixture;
use crate::recorder::PointLog;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{ByteSlice, SourcePath};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::types::{
    FieldRequest, FileRows, FillDemand, LanguageNaming, NamedRequest, NoteRequest, VisitRequest,
    WalkRequest, WordRequest,
};
use crate::subject::walk::concepts::numbered::interface::NumberedServicePort as _;
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::visit_fixture::Bound;
use crate::walk_fixture::FixtureWalk;
use crate::{store_table, walk_fixture};
use instrumentation::Off;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Element;
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Git tag referenced by frozen digest mismatch reports.
const FROZEN_TAG: &str = "pre-old-readers-deletion";

/// Creates a clean process-scoped temporary folder for one test case.
fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ryo-frozen-{label}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("stale temp folder removed");
    }
    std::fs::create_dir_all(&dir).expect("temp folder created");
    dir
}

/// Lists sorted entries inside `dir` matching `keep`.
fn sorted_entries(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("folder readable")
        .map(|entry| entry.expect("entry readable").path())
        .filter(|path| keep(path))
        .collect();
    paths.sort();
    paths
}

/// Formats `path` under `root` with `/` separators.
fn rel_slash(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("under root")
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Enumerates every routes sample (`relations/*/input.*`, `allocation/*`, `spelled/*`).
fn routes_samples(fixtures: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for folder in sorted_entries(&fixtures.join("relations"), Path::is_dir) {
        let is_input = |path: &Path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("input."))
        };
        for file in sorted_entries(&folder, is_input) {
            out.push(rel_slash(fixtures, &file));
        }
    }
    for sub in ["allocation", "spelled"] {
        for file in sorted_entries(&fixtures.join(sub), Path::is_file) {
            out.push(rel_slash(fixtures, &file));
        }
    }
    out
}

/// Enumerates frozen samples using the exact same sample set as routes.
fn frozen_samples(fixtures: &Path) -> Vec<String> {
    routes_samples(fixtures)
}

/// Compares a recorded digest file against `body`, naming truncation, differing line, and `FROZEN_TAG`.
fn differences_from_file(path: &Path, body: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec![format!("{}: the frozen file is missing", path.display())];
    };
    let (header, frozen): (Vec<_>, Vec<_>) = text.lines().partition(|line| line.starts_with('#'));
    let mut found = Vec::new();
    let expected = header
        .iter()
        .find_map(|line| line.strip_prefix("# lines: "))
        .and_then(|count| count.parse::<usize>().ok());
    if expected != Some(frozen.len()) {
        found.push(format!(
            "{}: header says {expected:?}, holds {}: it was cut",
            path.display(),
            frozen.len(),
        ));
    }
    let computed: Vec<&str> = body.lines().collect();
    let diff_pos = frozen
        .iter()
        .zip(&computed)
        .position(|(want, got)| want.split("\tadjudicated").next() != Some(*got));
    match diff_pos {
        Some(at) => found.push(format!(
            "{}: line {} differs: frozen {:?}, walk {:?} ({} lines frozen, {} from walk); tag `{FROZEN_TAG}`",
            path.display(),
            at + 1_usize,
            frozen[at],
            computed[at],
            frozen.len(),
            computed.len(),
        )),
        None if frozen.len() != computed.len() => found.push(format!(
            "{}: {} lines frozen, {} from walk; tag `{FROZEN_TAG}`",
            path.display(),
            frozen.len(),
            computed.len(),
        )),
        None => {}
    }
    found
}

/// Consumer recording sorted `fixture_tag` named rows for one sample file.
struct NamedRecorder<'a, T>
where
    T: Tables,
{
    /// Pooled worker table store.
    store: &'a mut T,
    /// Prepared `fixture_tag` schema.
    shape: &'a T::Prepared,
    /// Rendered row lines collected from this visit.
    rows: Vec<String>,
}

impl<T> NumberedConsumer for NamedRecorder<'_, T>
where
    T: Tables,
{
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<T: Tables, F: FactSource> ConsumeServicePort for Bound<'_, NamedRecorder<'_, T>, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, facts) = self;
        let mut writer = receiver.store.write_filled(receiver.shape);
        let req = NamedRequest {
            relations: &[walk_fixture::fixture_tag()],
            words: file.named_words,
        };
        assert_eq!(
            F::Named::from((&mut *facts, &mut [&mut writer][..]))
                .named(req)
                .0,
            vec![Ok(FileRows::Complete)],
            "named fill complete",
        );
        let slot = writer.filled().expect("valid named fill");
        let view = receiver.store.raw(&slot);
        let nodes = view.column(0_u32.into());
        let labels = view.column(1_u32.into());
        for idx in 0..usize::from(view.rows()) {
            let row = RowNumber::from(u32::try_from(idx).expect("row fits u32"));
            let pos = u32::try_from(u64::from(nodes.at(row)) & 0xffff_ffff).expect("pos fits u32");
            let span = Element::from((file.tree, Position::from(pos))).span;
            let sym = u32::try_from(u64::from(labels.at(row))).expect("sym fits u32");
            let bytes = &file.named_words[TextId::from(sym)];
            let label = std::str::from_utf8(bytes).expect("utf8 label");
            receiver.rows.push(format!(
                "{}..{}\t{label}",
                u32::from(span.start),
                u32::from(span.end),
            ));
        }
        let tbl = receiver.store.bound(&slot);
        receiver.store.release(tbl);
    }
}

/// Renders sorted SHA-256 digests of `fixture_tag` named rows across `samples` in canonical path order.
fn render_named_corpus(samples: &[(&str, &[u8])]) -> String {
    let kit = PointLog::default();
    let walk = crate::numbering::new(
        FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone())),
        crate::fixture_symbols::new(kit.clone()),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        crate::visit_fixture::cells(),
    )
    .expect("links");
    let (mut reader, mut store) = (walk.open_typed(), store_table::open_worker(Off));
    let tag = walk_fixture::fixture_tag();
    let tag_shape = store.prepare(&walk_fixture::named_shape(tag));
    let mut symbols = Symbols::default();
    let mut lines = Vec::new();
    for &(path, bytes) in samples {
        let request = WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(1_u32),
            source: ByteSlice::from(bytes),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        let mut recorder = NamedRecorder {
            store: &mut store,
            shape: &tag_shape,
            rows: Vec::new(),
        };
        crate::visit_fixture::visit(
            &mut reader,
            VisitRequest {
                request,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Unwanted,
            },
            &mut symbols,
            &mut recorder,
        )
        .expect("named walk ok");
        recorder.rows.sort_unstable();
        let mut hasher = Sha256::new();
        for row in &recorder.rows {
            hasher.update(row.as_bytes());
            hasher.update(b"\n");
        }
        let mut hex = String::new();
        for byte in hasher.finalize() {
            write!(hex, "{byte:02x}").expect("hex formatting succeeds");
        }
        lines.push(format!(
            "{path}\t{}\t{}\t{hex}",
            <&str>::from(tag.name),
            recorder.rows.len(),
        ));
    }
    lines.sort_unstable();
    lines.into_iter().fold(String::new(), |mut acc, line| {
        acc.push_str(&line);
        acc.push('\n');
        acc
    })
}

/// Resolves a fixture relation folder name (mapping `-` to `_`) against catalog and declared named relations.
fn resolve_relation_folder(
    folder: &str,
    walk: &impl WalkProviderServicePort,
) -> Result<String, String> {
    let normalized = folder.replace('-', "_");
    let catalog = crate::fixture_terms::catalog(Off);
    let in_catalog = catalog
        .all()
        .iter()
        .any(|&rel| <&str>::from(catalog.name(rel)).replace('-', "_") == normalized);
    let in_named = walk
        .named_declarations()
        .iter()
        .any(|decl| <&str>::from(decl.name).replace('-', "_") == normalized);
    if in_catalog || in_named {
        Ok(normalized)
    } else {
        Err(format!("unknown relation folder `{folder}`"))
    }
}

#[test]
fn the_frozen_samples_are_the_routes_samples() {
    let dir = temp_dir("frozen-samples");
    std::fs::create_dir_all(dir.join("relations/function")).expect("relations dir");
    std::fs::create_dir_all(dir.join("spelled")).expect("spelled dir");
    std::fs::write(dir.join("relations/function/input.fx"), "alpha").expect("relation sample");
    std::fs::write(dir.join("spelled/word.fx"), "beta").expect("spelled sample");
    let routes = routes_samples(&dir);
    assert!(
        routes.iter().any(|path| path == "spelled/word.fx"),
        "spelled file included: {routes:?}",
    );
    assert_eq!(
        routes,
        frozen_samples(&dir),
        "frozen matches routes sample set"
    );
    std::fs::remove_dir_all(&dir).expect("temp folder cleaned");
}

#[test]
fn the_tag_a_failure_names_exists() {
    let output = Command::new("git")
        .args([
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/tags/{FROZEN_TAG}"),
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("git executes");
    assert!(
        output.status.success(),
        "tag `{FROZEN_TAG}` must exist in git",
    );
}

#[test]
fn a_failure_names_the_tag_and_the_first_differing_line() {
    let dir = temp_dir("diff-msg");
    let file = dir.join("rows.digests");
    std::fs::write(&file, "# rows\n# lines: 2\na\tX\t1\tdead\nb\tY\t2\tbeef\n").expect("write");
    let diff = differences_from_file(&file, "a\tX\t1\tdead\nb\tY\t2\tcafe\n");
    assert_eq!(diff.len(), 1_usize, "single differing-line error: {diff:?}");
    assert!(
        diff[0].contains("line 2") && diff[0].contains(FROZEN_TAG),
        "{}",
        diff[0],
    );
    let short = differences_from_file(&file, "a\tX\t1\tdead\n");
    assert!(
        short.iter().any(|msg| msg.contains("lines frozen")),
        "{short:?}",
    );
    std::fs::write(&file, "# rows\n# lines: 3\na\tX\t1\tdead\nb\tY\t2\tbeef\n").expect("cut");
    assert!(
        differences_from_file(&file, "a\tX\t1\tdead\nb\tY\t2\tbeef\n")
            .iter()
            .any(|msg| msg.contains("it was cut")),
    );
    assert!(
        differences_from_file(&dir.join("missing.digests"), "")
            .iter()
            .any(|msg| msg.contains("missing")),
    );
    std::fs::remove_dir_all(&dir).expect("temp folder cleaned");
}

#[test]
fn record_then_verify_named_corpus() {
    let dir = temp_dir("named-corpus");
    let digest_file = dir.join("named.digests");
    let body = render_named_corpus(&[("a.fx", &b"one two"[..]), ("b.fx", &b"three"[..])]);
    std::fs::write(
        &digest_file,
        format!("# named\n# lines: {}\n{body}", body.lines().count()),
    )
    .expect("recorded");
    let reversed = render_named_corpus(&[("b.fx", &b"three"[..]), ("a.fx", &b"one two"[..])]);
    assert!(
        differences_from_file(&digest_file, &reversed).is_empty(),
        "reversed enumeration verifies",
    );
    let changed = render_named_corpus(&[("a.fx", &b"one two extra"[..]), ("b.fx", &b"three"[..])]);
    let diffs = differences_from_file(&digest_file, &changed);
    assert_eq!(
        diffs.len(),
        1_usize,
        "changed rows fail verification: {diffs:?}",
    );
    assert!(diffs[0].contains("line 1"), "{}", diffs[0]);
    std::fs::remove_dir_all(&dir).expect("temp folder cleaned");
}

#[test]
fn declared_relation_folders() {
    let walk = FixtureWalk::new(
        PointLog::default(),
        crate::fixture_symbols::new(PointLog::default()),
    );
    assert_eq!(
        resolve_relation_folder("token-link", &walk),
        Ok("token_link".to_owned()),
    );
    assert_eq!(
        resolve_relation_folder("function", &walk),
        Ok("function".to_owned()),
    );
    assert_eq!(
        resolve_relation_folder("fixture-tag", &walk),
        Ok("fixture_tag".to_owned()),
    );
    let err = resolve_relation_folder("not-a-relation", &walk).expect_err("unknown rejected");
    assert!(err.contains("not-a-relation"), "{err}");
}
