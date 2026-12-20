//! Linear growth check over generated CSS stylesheets of size N and 4N: verifies non-refused fills,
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

/// Generates a realistic CSS stylesheet with `count` rules exercising comments, imports, URLs,
/// string literals, declarations, functions, and `@media` blocks.
#[must_use = "generates a CSS stylesheet for growth testing"]
pub(super) fn generated_stylesheet(count: usize) -> String {
    let mut text = String::new();
    for each in 0..count {
        let written = write!(
            text,
            "/* rule {each} */\n@import \"part_{each}.css\";\n.card-{each}, #hero-{each} > a:hover {{ color: rgb({} 0 0 / 50%) !important; margin: 0 {}px; background: url(img/{each}.png) no-repeat; }}\n@media (min-width: {}em) {{ .card-{each} {{ padding: var(--gap-{each}); font: 700 1.5em/1.2 \"Open Sans\", sans-serif; }} }}\n",
            each % 256,
            each % 7,
            each % 90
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
            path: SourcePath::from("site.css"),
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
            answered: &answered,
            sink: &mut sink,
        },
    )
    .map_err(|err| format!("growth walk failed: {err:?}"))?;

    Ok((elements, per_relation))
}

/// Verifies row and element counts scale linearly between N and 4N generated stylesheets, with every
/// non-error catalog relation producing positive rows.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_css::factory::new failed: {err}"))?;
    let small_src = generated_stylesheet(32);
    let large_src = generated_stylesheet(128);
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
        "small generated stylesheet must emit non-zero elements and rows"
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

/// Inspect one file with the selected worker's bound facts.
struct Growth<'a> {
    /// Number of tree elements delivered.
    elements: &'a mut usize,
    /// Rows emitted for each catalog relation.
    per_relation: &'a mut BTreeMap<Relation, usize>,
    /// Catalog relations advertised by this worker.
    answered: &'a [Relation],
    /// Reusable column buffers for this series of fills.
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
            answered,
            sink,
        } = self;

        *elements = usize::from(FileSummary::from(file.tree).elements);
        for &rel in answered {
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
