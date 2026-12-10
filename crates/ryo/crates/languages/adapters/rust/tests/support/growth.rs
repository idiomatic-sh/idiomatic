//! Linear growth check over generated Rust modules of size N and 4N.

use super::contract::{EmptyProject, QuietKit, all_columns};
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Coverage, FieldRequest, FileId, FileTree,
    LanguageConnection, LanguageNaming, NoteRequest, Relation, RelationNeeds, SourcePath, Symbols,
    TreeRead as _, VisitRequest, WalkRequest,
};
use std::fmt::Write as _;

/// Generates a realistic Rust module with `count` structs and mutually calling functions.
#[must_use = "generates a Rust source module for growth testing"]
pub(super) fn generated_module(count: usize) -> String {
    let mut text = String::from("use std::fmt::Debug;\n");
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "\n#[derive(Debug)]\npub struct Item{each} {{\n    pub value: u64,\n}}\n\npub fn function_{each}(input: &Item{each}) -> u64 {{\n    let doubled = input.value * 2;\n    if doubled > {each} {{\n        function_{prev}(&Item{prev} {{ value: doubled }})\n    }} else {{\n        doubled\n    }}\n}}\n",
        );
        assert_eq!(written, Ok(()), "writing to a String cannot fail");
    }
    text
}

/// Walks `source` filling every answered catalog relation and returns `(element_count, total_rows)`.
fn walk_all_rows(linked: &LanguageConnection, source: &str) -> Result<(usize, usize), String> {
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
                )
        })
        .collect();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("lib.rs"),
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
    let mut elements = 0_usize;
    let mut total_rows = 0_usize;
    let mut sink = ColumnSink::default();
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            elements = usize::from(file.tree.element_count());
            for &rel in &answered {
                sink.recycle();
                let demand = all_columns(CatalogService.kinds(rel).len());
                drop(file.facts.fill(rel, &demand, file.fact_words, &mut sink));
                total_rows += sink.columns.first().map_or(0, Vec::len);
            }
        })
        .map_err(|err| format!("growth walk failed: {err:?}"))?;
    Ok((elements, total_rows))
}

/// Verifies row and element counts scale linearly between N and 4N generated functions.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked =
        ryo_rust::linked(QuietKit).map_err(|err| format!("ryo_rust::linked failed: {err}"))?;
    let small_src = generated_module(32);
    let large_src = generated_module(128);
    let (small_elems, small_rows) = walk_all_rows(&linked, &small_src)?;
    let (large_elems, large_rows) = walk_all_rows(&linked, &large_src)?;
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
