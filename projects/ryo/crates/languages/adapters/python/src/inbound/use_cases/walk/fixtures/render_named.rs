//! Checks for `uses_project`, ordered `render`, and ordered `named` relation fills.

use crate::domain::indent_region::constants::INDENT_REGION;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use ryo_language::walk::interface::WalkProviderServicePort as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, LanguageNaming, NoteRequest, Offset, ProjectUse,
    Relation, RenderContext, RenderOutcome, RenderRequest, SourcePath, TableFill, TreeRead as _,
    VisitRequest, WalkError, WalkRequest, WordRequest, name_ref_literal,
    unknown_reason_from_le_bytes,
};

/// Verifies `uses_project()` reports `ProjectUse::Reads` both directly and via `linked()`.
pub(in super::super) fn check_uses_project() -> String {
    let walk = python_walk();
    if walk.uses_project() != ProjectUse::Reads {
        return format!("direct uses_project was {:?}", walk.uses_project());
    }
    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return format!("linked failed: {error}"),
    };
    if connection.walk().uses_project() != ProjectUse::Reads {
        return format!(
            "linked uses_project was {:?}",
            connection.walk().uses_project()
        );
    }
    String::new()
}

/// Checks unsupported-render reason 24 against `semantics/unsupported.py`.
fn check_unsupported_render_reason(
    reader: &mut dyn ryo_language::NumberedReader<Instruments = QuietKit>,
    tree: &mut FileTree<QuietKit>,
    symbols: &mut ryo_language::Symbols,
    faults: &mut Vec<String>,
) -> Result<(), WalkError> {
    let unsupported_bytes =
        include_bytes!("../../../../../tests/fixtures/semantics/unsupported.py");
    let unsupported_request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("semantics/unsupported.py"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(unsupported_bytes.as_slice()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    reader.visit(unsupported_request, tree, symbols, &mut |file, _symbols| {
        let count = u32::try_from(usize::from(file.tree.node_count())).unwrap_or(u32::MAX);
        let target_pos = (0..count)
            .map(ryo_language::Position::from)
            .find(|&pos| {
                let span = file.tree.span_of(pos);
                span.start == Offset::from(9_u32) && span.end == Offset::from(21_u32)
            })
            .unwrap_or(ryo_language::Position::from(0_u32));
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        match file.facts.render(
            RenderRequest {
                node: target_pos,
                context: &RenderContext::from("attribute-receiver".to_owned()),
            },
            &mut words,
        ) {
            Ok(outcome) => {
                let expected = RenderOutcome::Unsupported(ryo_language::RenderReason::from(
                    u8::from(unknown_reason_from_le_bytes((24_u8).to_le_bytes())),
                ));
                if format!("{outcome:?}") != format!("{expected:?}") {
                    faults.push(format!("expected {expected:?}, got {outcome:?}"));
                }
            }
            Err(error) => faults.push(format!("unsupported render errored: {error:?}")),
        }
    })?;
    Ok(())
}

/// Verifies ordered `render` requests and unsupported reason 24.
pub(in super::super) fn check_render_in_request_order() -> Result<String, WalkError> {
    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let source = b"def f(a):\n    return (a + 1).real\n";
    let mut reader = connection.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = ryo_language::Symbols::default();
    let visit_request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("render_order.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_slice()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut faults = Vec::new();
    reader.visit(
        visit_request,
        &mut tree,
        &mut symbols,
        &mut |file, _symbols| {
            let count = u32::try_from(usize::from(file.tree.node_count())).unwrap_or(u32::MAX);
            let paren_pos = (0..count)
                .map(ryo_language::Position::from)
                .find(|&pos| file.tree.span_of(pos).start == Offset::from(21_u32))
                .unwrap_or(ryo_language::Position::from(0_u32));
            let requests = [
                RenderRequest {
                    node: paren_pos,
                    context: &RenderContext::from("attribute-receiver".to_owned()),
                },
                RenderRequest {
                    node: ryo_language::Position::from(0_u32),
                    context: &RenderContext::from("attribute-receiver".to_owned()),
                },
                RenderRequest {
                    node: paren_pos,
                    context: &RenderContext::from("attribute-receiver".to_owned()),
                },
            ];
            let mut render_words = ryo_language::Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
                &ryo_language::FrozenDictionary::default(),
            );
            let mut outcomes = Vec::with_capacity(requests.len());
            for req in requests {
                match file.facts.render(req, &mut render_words) {
                    Ok(outcome) => outcomes.push(outcome),
                    Err(error) => {
                        faults.push(format!("render failed: {error:?}"));
                        return;
                    }
                }
            }
            if outcomes.len() != 3_usize {
                faults.push(format!("expected 3 outcomes, got {}", outcomes.len()));
                return;
            }
            if format!("{:?}", outcomes[0]) != format!("{:?}", outcomes[2]) {
                faults.push(format!(
                    "duplicate render mismatch: {:?} vs {:?}",
                    outcomes[0], outcomes[2]
                ));
            }
            if !matches!(
                outcomes[1],
                RenderOutcome::NotApplicable | RenderOutcome::Unsupported(_)
            ) {
                faults.push(format!(
                    "module root rendered unexpectedly: {:?}",
                    outcomes[1]
                ));
            }
            if let RenderOutcome::Rendered(text_id) = outcomes[0]
                && <&[u8]>::from(ryo_language::TextBytes::from(&render_words[text_id])).is_empty()
            {
                faults.push("rendered text was empty".to_owned());
            }
            let rendered_any = (0..count).map(ryo_language::Position::from).any(|pos| {
                let req = RenderRequest {
                    node: pos,
                    context: &RenderContext::from("attribute-receiver".to_owned()),
                };
                matches!(
                    file.facts.render(req, &mut render_words),
                    Ok(RenderOutcome::Rendered(text_id))
                        if !<&[u8]>::from(ryo_language::TextBytes::from(&render_words[text_id])).is_empty()
                )
            });
            if !rendered_any {
                faults.push("python failed to produce any Rendered outcome".to_owned());
            }
        },
    )?;
    check_unsupported_render_reason(&mut *reader, &mut tree, &mut symbols, &mut faults)?;
    Ok(faults.join("\n"))
}

/// Verifies named-fill schema mismatch (wrong columns) and short `out` slice return one result per
/// requested relation without truncating.
fn check_named_schema_mismatch(
    file: &mut ryo_language::NumberedFile<'_, QuietKit>,
    named_words: &mut ryo_language::Dictionary,
    path: &str,
    faults: &mut Vec<String>,
) {
    let wrong_cols = ryo_language::FileRelation {
        name: INDENT_REGION.name,
        columns: &[],
    };
    let mismatch_refs = [&wrong_cols, &INDENT_REGION];
    let mut unknown_sink = ColumnSink::default();
    let mut short_out: [&mut dyn TableFill; 1] = [&mut unknown_sink];
    let mismatch_req = ryo_language::NamedRequest {
        relations: &mismatch_refs,
        words: named_words,
    };
    let mismatch_results = file.facts.named(mismatch_req, &mut short_out);
    if mismatch_results.len() != 2_usize
        || !matches!(mismatch_results[0], Err(WalkError::Unsupported))
        || !matches!(mismatch_results[1], Err(WalkError::Unsupported))
    {
        faults.push(format!(
            "named schema mismatch / short out gave unexpected results for {path}: {mismatch_results:?}"
        ));
    }
}

/// Verifies ordered `named` relation fills keep declared and unknown results and words separate.
pub(in super::super) fn check_ordered_named_results() -> Result<String, WalkError> {
    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let mut reader = connection.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = ryo_language::Symbols::default();
    let unknown_decl = ryo_language::FileRelation {
        name: name_ref_literal(b"no-such-named-relation"),
        columns: &[],
    };
    let both = [INDENT_REGION, unknown_decl];
    let files: &[(&str, &[u8])] = &[
        ("first.py", b"def a():\n    x = 1\n    return x\n"),
        (
            "second.py",
            b"class B:\n    def m(self):\n        return 2\n",
        ),
    ];
    let mut faults = Vec::new();
    for (idx, (path, bytes)) in files.iter().enumerate() {
        let walk_req = WalkRequest {
            path: SourcePath::from(*path),
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            source: ByteSlice::from(*bytes),
            fields: FieldRequest::Wanted,
        };
        let request = VisitRequest {
            request: walk_req,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader.visit(
            request,
            &mut tree,
            &mut symbols,
            &mut |mut file, _symbols| {
                let mut cat_sink = ColumnSink::default();
                let demand = crate::fixtures::walking::whole_demand(Relation::Function);
                let _unused =
                    file.facts
                        .fill(Relation::Function, &demand, file.fact_words, &mut cat_sink);
                if cat_sink.columns.first().map_or(0_usize, Vec::len) < 1_usize {
                    faults.push(format!("missing Function rows for {path}"));
                }
                let mut named_words = ryo_language::Dictionaries::layer(
                    &ryo_language::testing::dictionaries::factory::new(QuietKit),
                    &ryo_language::FrozenDictionary::default(),
                );
                let mut indent_sink = ColumnSink::default();
                let mut unknown_sink = ColumnSink::default();
                let mut sinks: [&mut dyn TableFill; 2] = [&mut indent_sink, &mut unknown_sink];
                let named_refs = [&both[0], &both[1]];
                let named_req = ryo_language::NamedRequest {
                    relations: &named_refs,
                    words: &mut named_words,
                };
                let results = file.facts.named(named_req, &mut sinks);
                if results.len() != 2_usize {
                    faults.push(format!("expected 2 named results for {path}"));
                    return;
                }
                if let Err(err) = &results[0] {
                    faults.push(format!("indent-region failed for {path}: {err:?}"));
                }
                if !matches!(results[1], Err(WalkError::Unsupported)) {
                    faults.push(format!(
                        "unknown named relation did not return Unsupported: {:?}",
                        results[1]
                    ));
                }
                if indent_sink.columns.first().map_or(0_usize, Vec::len) < 1_usize {
                    faults.push(format!("indent-region emitted no rows for {path}"));
                }
                check_named_schema_mismatch(&mut file, &mut named_words, path, &mut faults);
            },
        )?;
    }
    Ok(faults.join("\n"))
}
