//! Linear growth check over generated Go files and `go.mod` manifests of size N and 4N: verifies
//! non-refused fills, positive per-relation row counts, and linear element and row scaling.

use super::contract;
use super::observe::QuietKit;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use std::collections::BTreeMap;
use std::fmt::Write as _;
/// Generates a realistic Go file with `count` structs, interfaces, embedded types, methods,
/// functions, comments, build constraints, imports, assignments, string literals, and calls.
#[must_use = "generates a Go source module for growth testing"]
pub(super) fn generated_module(count: usize) -> String {
    let mut text = String::new();
    for each in 0..count {
        let written = writeln!(text, "//go:build tag_{each}");
        assert_eq!(written, Ok(()), "writing build tag to String cannot fail");
    }
    text.push_str("\npackage generated\n\nimport (\n");
    for each in 0..count {
        let written = writeln!(text, "\tp{each} \"example.com/pkg/p{each}\"");
        assert_eq!(written, Ok(()), "writing import to String cannot fail");
    }
    text.push_str(")\n\n");
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "// Base{each} is an embedded type.\ntype Base{each} struct {{ V int }}\n// Item{each} embeds Base{each}.\ntype Item{each} struct {{\n\tBase{each}\n\tValue int\n}}\n// Fn{each} exercises annotations, assignments, calls, strings, scopes, and resolution.\nfunc Fn{each}(input *Item{each}) int {{\n\tvar doubled int = input.Value\n\tdoubled = doubled + 1\n\tlabel := \"item_{each}\"\n\t_ = label\n\t_ = p{each}.Use\n\tif doubled > {each} {{\n\t\treturn Fn{prev}(&Item{prev}{{Value: doubled}})\n\t}}\n\treturn doubled\n}}\n\n",
        );
        assert_eq!(written, Ok(()), "writing Go block to String cannot fail");
    }
    text
}

/// Generates a `go.mod` file with `count` `require` blocks and entries.
#[must_use = "generates a go.mod manifest for growth testing"]
pub(super) fn generated_go_mod(count: usize) -> String {
    let mut text = String::from("module example.com/generated\n\ngo 1.24\n\n");
    for each in 0..count {
        let written = write!(
            text,
            "require (\n\texample.com/dep{each} v1.0.{each}\n)\n\n"
        );
        assert_eq!(written, Ok(()), "writing go.mod to String cannot fail");
    }
    text
}

/// Walks `source` at `path` filling `relations` and returns `(element_count, per_relation_rows)`.
fn walk_relations(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    path: &str,
    source: &str,
    relations: &[Relation],
) -> Result<(usize, BTreeMap<Relation, usize>), String> {
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut elements = 0_usize;
    let mut per_relation = BTreeMap::new();
    let mut sink = ColumnSink::default();

    super::tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        Growth {
            elements: &mut elements,
            per_relation: &mut per_relation,
            relations,
            sink: &mut sink,
        },
    )
    .map_err(|err| format!("growth walk failed for {path}: {err:?}"))?;

    Ok((elements, per_relation))
}

/// Checks linear scaling between N and 4N counts for one file kind.
fn assert_linear_band(
    label: &str,
    small_elems: usize,
    large_elems: usize,
    small_by_rel: &BTreeMap<Relation, usize>,
    large_by_rel: &BTreeMap<Relation, usize>,
) {
    let small_rows: usize = small_by_rel.values().sum();
    let large_rows: usize = large_by_rel.values().sum();
    for (&rel, &small_count) in small_by_rel {
        if rel == Relation::SyntaxError {
            continue;
        }
        let large_count = large_by_rel.get(&rel).copied().unwrap_or(0);
        assert!(
            small_count > 0 && large_count > small_count,
            "{label} relation {rel:?} must emit positive growing rows (small={small_count}, large={large_count})"
        );
        assert!(
            large_count <= small_count * 5 && large_count >= small_count * 3,
            "{label} relation {rel:?} growth out of linear band: small={small_count}, large={large_count}"
        );
    }
    assert!(
        small_elems > 0 && small_rows > 0,
        "{label} small generated input must emit non-zero elements and rows"
    );
    assert!(
        large_elems <= small_elems * 5 && large_elems >= small_elems * 3,
        "{label} element growth out of linear band: small={small_elems}, large={large_elems}"
    );
    assert!(
        large_rows <= small_rows * 5 && large_rows >= small_rows * 3,
        "{label} row growth out of linear band: small={small_rows}, large={large_rows}"
    );
}

/// Verifies row and element counts scale linearly between N and 4N generated Go modules and
/// `go.mod` manifests, with every non-error catalog relation producing positive rows.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
    let walk = linked.as_ref().walk.as_ref();
    let go_relations: Vec<Relation> = ryo_provider_fixtures::catalog(QuietKit)
        .all()
        .iter()
        .copied()
        .filter(|rel| {
            walk.coverage(*rel) == Coverage::Answers
                && !matches!(
                    rel,
                    Relation::SyntaxTree
                        | Relation::SyntaxChild
                        | Relation::SemanticSyntax
                        | Relation::SemanticChild
                        | Relation::Entry
                        | Relation::Mapping
                )
        })
        .collect();
    let mod_relations = [Relation::Entry, Relation::Mapping];

    let small_go = generated_module(16);
    let large_go = generated_module(64);
    let (small_elems, small_by_rel) =
        walk_relations(&linked, "generated.go", &small_go, &go_relations)?;
    let (large_elems, large_by_rel) =
        walk_relations(&linked, "generated.go", &large_go, &go_relations)?;
    assert_linear_band("go", small_elems, large_elems, &small_by_rel, &large_by_rel);

    let small_mod = generated_go_mod(16);
    let large_mod = generated_go_mod(64);
    let (small_mod_elems, small_mod_rels) =
        walk_relations(&linked, "go.mod", &small_mod, &mod_relations)?;
    let (large_mod_elems, large_mod_rels) =
        walk_relations(&linked, "go.mod", &large_mod, &mod_relations)?;
    assert_linear_band(
        "go.mod",
        small_mod_elems,
        large_mod_elems,
        &small_mod_rels,
        &large_mod_rels,
    );
    Ok(())
}

/// Inputs and observations for a single growth visit.
struct Growth<'a> {
    /// Total number of visited elements.
    elements: &'a mut usize,
    /// Delivered row counts by relation.
    per_relation: &'a mut BTreeMap<Relation, usize>,
    /// Relations to read.
    relations: &'a [Relation],
    /// Reusable column storage.
    sink: &'a mut ColumnSink,
}
impl CheckFile for Growth<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            elements,
            per_relation,
            relations,
            sink,
        } = self;

        *elements = usize::from(FileSummary::from(file.tree).elements);
        for &rel in relations {
            sink.recycle();
            let demand =
                contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len());
            let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "growth fill unexpectedly refused {rel:?}: {answer:?}"
            );
            let count = sink.columns.first().map_or(0, Vec::len);
            let _: Option<usize> = per_relation.insert(rel, count);
        }
    }
}
