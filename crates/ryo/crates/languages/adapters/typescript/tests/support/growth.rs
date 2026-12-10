//! Linear growth checks over generated TypeScript modules of size `N` and `4N`.

use super::contract::{EmptyProject, QuietKit, all_columns};
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Coverage, FactAnswer, FieldRequest, FileId, FileTree,
    LanguageConnection, LanguageNaming, NoteRequest, Relation, RelationNeeds, SourcePath, Symbols,
    TreeRead as _, VisitRequest, WalkRequest,
};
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
fn measure_size(linked: &LanguageConnection, count: usize) -> Result<(usize, usize), String> {
    let source = generated_module(count);
    let walk = linked.walk();
    let answered: Vec<Relation> = CatalogService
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
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let project = EmptyProject::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("growth.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&answered),
        named: &[],
        project: &project,
    };
    let mut total_rows = 0_usize;
    let mut elements = 0_usize;
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            elements = usize::from(file.tree.element_count());
            for &rel in &answered {
                sink.recycle();
                let demand = all_columns(CatalogService.kinds(rel).len());
                let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "growth fill for {rel:?} must answer: {answer:?}"
                );
                let rows = sink.columns.first().map_or(0, Vec::len);
                total_rows = total_rows.saturating_add(rows);
            }
        })
        .map_err(|err| format!("growth visit failed at count={count}: {err:?}"))?;
    Ok((elements, total_rows))
}

/// Verifies linear row and syntax-element scaling between `N = 32` and `4N = 128`.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = ryo_typescript::linked(QuietKit)
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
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
