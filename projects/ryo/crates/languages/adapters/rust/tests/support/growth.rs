//! Linear growth check over generated Rust modules of size N and 4N: verifies non-refused fills,
//! positive per-relation row counts, and linear element and row scaling.
use super::contract;
use super::contract::QuietKit;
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

/// Generates a realistic Rust module with `count` structs, traits, impls, comments, attributes,
/// imports, assignments, string/numeric literals, and mutually calling functions.
#[must_use = "generates a Rust source module for growth testing"]
pub(super) fn generated_module(count: usize) -> String {
    let mut text = String::new();
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "// item {each}\nuse std::fmt::Debug as Debug{each};\n\n#[derive(Debug)]\n#[allow(dead_code)]\npub trait Trait{each}: Debug{each} {{\n    fn req(&self) -> u64;\n}}\n\npub struct Item{each} {{\n    pub value: u64,\n}}\n\nimpl Trait{each} for Item{each} {{\n    fn req(&self) -> u64 {{\n        self.value\n    }}\n}}\n\npub fn function_{each}(input: &Item{each}) -> u64 {{\n    let mut doubled: u64 = input.value * 2;\n    doubled = doubled + 1;\n    let label: &str = \"item_{each}\";\n    let _ = label;\n    if doubled > {each} {{\n        function_{prev}(&Item{prev} {{ value: doubled }})\n    }} else {{\n        doubled\n    }}\n}}\n",
        );
        assert_eq!(written, Ok(()), "writing to a String cannot fail");
    }
    text
}

/// Walks `source` filling every non-tree answered catalog relation and returns
/// `(element_count, per_relation_rows)`.
fn walk_all_rows(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    source: &str,
) -> Result<(usize, BTreeMap<Relation, usize>), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered: Vec<Relation> = ryo_provider_fixtures::catalog(QuietKit)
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
                )
        })
        .collect();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("lib.rs"),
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
            answered,
            elements: &mut elements,
            sink: &mut sink,
            per_relation: &mut per_relation,
        },
    )
    .map_err(|err| format!("growth walk failed: {err:?}"))?;

    Ok((elements, per_relation))
}

/// Verifies row and element counts scale linearly between N and 4N generated modules, with every
/// non-error catalog relation producing positive rows.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    let small_src = generated_module(32);
    let large_src = generated_module(128);
    let (small_elems, small_by_rel) = walk_all_rows(&linked, &small_src)?;
    let (large_elems, large_by_rel) = walk_all_rows(&linked, &large_src)?;
    let small_rows: usize = small_by_rel.values().sum();
    let large_rows: usize = large_by_rel.values().sum();
    for (&rel, &small_count) in &small_by_rel {
        if rel == Relation::SyntaxError {
            continue;
        }
        let large_count = large_by_rel.get(&rel).copied().unwrap_or(0);
        assert!(
            small_count > 0 && large_count > small_count,
            "relation {rel:?} must emit positive growing rows (small={small_count}, large={large_count})"
        );
        assert!(
            large_count <= small_count * 5 && large_count >= small_count * 3,
            "relation {rel:?} growth out of linear band: small={small_count}, large={large_count}"
        );
    }
    assert!(
        small_elems > 0 && small_rows > 0,
        "small generated module must emit non-zero elements and rows"
    );
    assert!(
        large_elems <= small_elems * 5 && large_elems >= small_elems * 3,
        "element growth out of linear band: small={small_elems}, large={large_elems}"
    );
    assert!(
        large_rows <= small_rows * 5 && large_rows >= small_rows * 3,
        "row growth out of linear band: small={small_rows}, large={large_rows}"
    );
    Ok(())
}

/// Inspect this request before its tree and symbols are released.
struct Growth<'a> {
    /// Catalog relations selected by this provider.
    answered: Vec<Relation>,
    /// Number of syntax elements seen.
    elements: &'a mut usize,
    /// Reusable column buffers for this fill.
    sink: &'a mut ColumnSink,
    /// Row counts indexed by relation.
    per_relation: &'a mut BTreeMap<Relation, usize>,
}
impl CheckFile for Growth<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            answered,
            elements,
            sink,
            per_relation,
        } = self;

        *elements = usize::from(FileSummary::from(file.tree).elements);
        for &rel in &answered {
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
