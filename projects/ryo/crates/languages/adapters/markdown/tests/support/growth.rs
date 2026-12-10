//! Linear growth check over generated Markdown documents of size N and 4N: verifies non-refused
//! fills, positive per-relation row counts, and linear element and row scaling.

use super::contract::{EmptyProject, QuietKit, all_columns};
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Coverage, FactAnswer, FieldRequest, FileId, FileTree,
    LanguageConnection, LanguageNaming, NoteRequest, Relation, RelationNeeds, SourcePath, Symbols,
    TreeRead as _, VisitRequest, WalkRequest,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Generates a rich Markdown document with `count` sections exercising every non-error Markdown
/// catalog relation (`Comment`, `Defines`, `Prose`, `Reference`, `Scope`, `SourceLocation`,
/// `StringLiteral`).
#[must_use = "generates a Markdown document for growth and allocation testing"]
pub(super) fn generated_document(count: usize) -> String {
    let mut text = String::from("---\ntitle: generated\n---\n");
    for each in 0..count {
        let written = write!(
            text,
            "\n<!-- note {each} -->\n\n## Section {each}\n\nSome *prose* with `code_{each}` and a [link](https://example.com/{each}) plus [rel](../doc_{each}.md#top).\n\n- one\n  - two [^n{each}]\n- [x] three\n\n```rust\nfn f{each}() {{}}\n```\n\n> a quote\n\n| a | b |\n|---|---|\n| {each} | x |\n\n[^n{each}]: a note\n",
        );
        assert_eq!(written, Ok(()), "writing to a String cannot fail");
    }
    text
}

/// Walks `source` filling every non-tree answered catalog relation and returns
/// `(element_count, per_relation_rows)`.
fn walk_all_rows(
    linked: &LanguageConnection,
    source: &str,
) -> Result<(usize, BTreeMap<Relation, usize>), String> {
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
            path: SourcePath::from("docs/guide.md"),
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
    let mut called = false;
    let mut elements = 0_usize;
    let mut per_relation = BTreeMap::new();
    let mut sink = ColumnSink::default();
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            called = true;
            elements = usize::from(file.tree.element_count());
            for &rel in &answered {
                sink.recycle();
                let demand = all_columns(CatalogService.kinds(rel).len());
                let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
                assert!(
                    !matches!(answer, FactAnswer::Refused(_)),
                    "growth fill unexpectedly refused {rel:?}: {answer:?}"
                );
                let count = sink.columns.first().map_or(0, Vec::len);
                let _: Option<usize> = per_relation.insert(rel, count);
            }
        })
        .map_err(|err| format!("growth walk failed: {err:?}"))?;
    assert!(called, "growth visit callback did not run");
    Ok((elements, per_relation))
}

/// Verifies row and element counts scale linearly between N and 4N generated documents, with every
/// non-error catalog relation producing positive rows.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let linked = ryo_markdown::linked(QuietKit)
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
    let small_src = generated_document(32);
    let large_src = generated_document(128);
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
        "small generated document must emit non-zero elements and rows"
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
