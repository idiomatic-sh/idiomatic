//! Linear growth checks over generated TypeScript modules of size `N` and `4N`.
use super::contract;
use super::contract::QuietKit;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::FillExtent;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;

use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::fmt::Write as _;

/// Generates a valid TypeScript module with `count` independent classes, interfaces, decorators,
/// functions, calls, imports, literals, regexes, and control flow.
#[must_use = "generates synthetic TypeScript source for growth and allocation tests"]
pub(crate) fn generated_module(count: usize) -> String {
    let mut text = String::from("'use strict';\n");
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "// item {each}\nimport {{ helper_{each} }} from './mod_{each}';\nexport interface Spec_{each} {{ value: number; }}\nfunction deco_{each}(_target: unknown): void {{}}\n@deco_{each}\nexport class Box_{each} implements Spec_{each} {{\n  public value: number = {each};\n}}\nexport function run_{each}(arg: Box_{each}): number {{\n  let total: number = arg.value + {each};\n  total = total + 1;\n  const label: string = \"label_{each}\";\n  const re = /ab+c/gi;\n  if (total > {prev}) {{\n    return helper_{each}(total, label, re);\n  }}\n  return total;\n}}\n",
        );
        assert_eq!(
            written,
            Ok(()),
            "writing generated TypeScript to String cannot fail"
        );
    }
    text
}

/// Counts total rows written across all non-tree, non-error answered relations plus element count.
fn measure_size(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    count: usize,
) -> Result<(usize, usize), String> {
    let source = generated_module(count);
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
                        | Relation::SyntaxError
                )
        })
        .collect();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("growth.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut total_rows = 0_usize;
    let mut elements = 0_usize;
    super::tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        Growth {
            elements: &mut elements,
            total_rows: &mut total_rows,
            sink: &mut sink,
            answered: &answered,
        },
    )
    .map_err(|err| format!("growth visit failed at count={count}: {err:?}"))?;
    Ok((elements, total_rows))
}

/// Verifies linear row and syntax-element scaling between `N = 32` and `4N = 128`.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
    let (small_elems, small_rows) = measure_size(&linked, 32)?;
    let (large_elems, large_rows) = measure_size(&linked, 128)?;
    assert!(
        small_elems > 0 && small_rows > 0,
        "small growth walk must emit elements and rows"
    );
    assert!(
        large_elems > small_elems.saturating_mul(3) && large_elems <= small_elems.saturating_mul(5),
        "elements should scale linearly with 4x input: small={small_elems}, large={large_elems}"
    );
    assert!(
        large_rows > small_rows.saturating_mul(3) && large_rows <= small_rows.saturating_mul(5),
        "rows should scale linearly with 4x input: small={small_rows}, large={large_rows}"
    );
    Ok(())
}

/// Inspect one accepted file and its selected relation readers.
struct Growth<'a> {
    /// Number of elements in the visited tree.
    elements: &'a mut usize,
    /// Rows emitted across all demands.
    total_rows: &'a mut usize,
    /// Reusable output columns.
    sink: &'a mut ColumnSink,
    /// Relations advertised by this worker.
    answered: &'a [Relation],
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
            total_rows,
            sink,
            answered,
        } = self;
        *elements = usize::from(FileSummary::from(file.tree).elements);
        for &rel in answered {
            sink.recycle();
            let demand =
                contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len());
            let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            assert!(
                answer == FactAnswer::Answered(FillExtent::Asked),
                "growth fill for {rel:?} must answer: {answer:?}"
            );
            let rows = sink.columns.first().map_or(0, Vec::len);
            *total_rows = total_rows.saturating_add(rows);
        }
    }
}
