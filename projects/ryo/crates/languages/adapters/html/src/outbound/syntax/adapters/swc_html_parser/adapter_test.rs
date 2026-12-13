//! The `swc_html_parser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::{kind_bits, kind_name, kind_of};
use crate::fixtures::contract::{Cell, OracleRows, RelationRows};
use crate::fixtures::contracts::{syntax, walk};
use crate::outbound::syntax::fixtures::contract::{check, elements_of};
use crate::outbound::syntax::fixtures::library;
use crate::outbound::syntax::interface::SyntaxPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    Count, ElementForm, Fillers as _, Integer, Position, Relation, SourcePath, TextCarriage,
    TokenText, TreeRead as _, TreeText as _,
};
use serde_json::Value as JsonValue;

/// Scenarios exercising `SyntaxSwcHtmlParserAdapter`.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Empty HTML document yields implied html/head/body elements.
    Empty,
    /// Single character yields both native text node and lexical characters token.
    Text,
    /// Use the selected lexical writer for the recorded characters.
    Lexical,
    /// Negative control: mutating an independent parse5 reference tree must be rejected.
    ChangedReference,
    /// Every pinned document in `tests/fixtures/standard/parse5.json` matches the independent oracle.
    EveryReference,
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = String;
/// Case failure type.
type Failure = String;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("selected_lexical_writer_replaces_character_token"),
        word: Word::Succeeds,
        input: || Given::Lexical,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_pinned_document_including_invalid_html_matches_parse5"),
        word: Word::Succeeds,
        input: || Given::EveryReference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_changed_independent_dom_is_a_difference"),
        word: Word::Succeeds,
        input: || Given::ChangedReference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_document_contains_its_implied_html_head_and_body"),
        word: Word::Succeeds,
        input: || Given::Empty,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("native_text_and_lexical_characters_are_both_preserved"),
        word: Word::Succeeds,
        input: || Given::Text,
        expect: Expect::Value(String::new()),
    },
];

/// Runs one `swc_html_parser` adapter scenario.
fn subject(input: Input) -> Result<Value, Failure> {
    let (actual, expected) = match input {
        Given::Lexical => (selected_last_token()?, "comment-token"),
        Given::Empty => {
            let shown = elements_of(&syntax(), "")
                .map_err(|err| format!("walk failed: {err:?}"))?
                .iter()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)))
                .collect::<Vec<_>>()
                .join(" ");
            (
                shown,
                "source-file document document-mode element name namespace element name namespace element name namespace",
            )
        }
        Given::Text => {
            let shown = elements_of(&syntax(), "a")
                .map_err(|err| format!("walk failed: {err:?}"))?
                .iter()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)))
                .collect::<Vec<_>>()
                .join(" ");
            (
                shown,
                "source-file document document-mode element name namespace element name namespace element name namespace text value characters",
            )
        }
        Given::ChangedReference => (changed_reference()?, "rejected"),
        Given::EveryReference => (every_reference()?, "135 trees"),
    };
    assert_eq!(
        actual, expected,
        "swc_html_parser adapter scenario mismatch"
    );
    Ok(String::new())
}

#[test]
fn succeeds() {
    check(&syntax());
    run(CASES, Word::Succeeds, subject);
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = ryo_language::writer(&mut tree, Count::from(64_usize));
    syntax()
        .read(
            SyntaxSource(b"<p>\xc3\xa9\xfftail"),
            SourcePath::from("bad.html"),
            &mut builder,
        )
        .expect("the valid prefix is parsed");
    let built = ryo_language::finished(&mut builder);
    let names = (0..u32::try_from(usize::from(built.element_count())).expect("small test tree"))
        .map(|at| <&str>::from(kind_name(kind_of(built.kind_of(Position::from(at))))))
        .collect::<Vec<_>>();
    assert!(
        names.ends_with(&["start-tag", "characters", "error"]),
        "{names:?}"
    );
    let error = built
        .diagnostics()
        .find(|each| <&str>::from(each.message) == super::constants::NOT_UTF8)
        .expect("invalid source suffix");
    assert_eq!((u32::from(error.start), u32::from(error.end)), (5, 10));
}

/// Projects `syntax_tree` and `syntax_child` rows directly from the `FileTree` built by `SyntaxSwcHtmlParserAdapter`.
fn runtime_rows(source: &str) -> Result<OracleRows, String> {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = ryo_language::writer(&mut tree, Count::from(64_usize));
    syntax()
        .read(
            SyntaxSource(source.as_bytes()),
            SourcePath::from("a.html"),
            &mut builder,
        )
        .map_err(|err| format!("adapter walk failed: {err:?}"))?;
    let finished = ryo_language::finished(&mut builder);
    let count = u32::try_from(usize::from(finished.element_count())).unwrap_or(u32::MAX);
    let mut tree_rows = Vec::new();
    let mut child_rows = Vec::new();
    let walk = walk();
    for id in (0_u32..count).map(Position::from) {
        let kind = kind_of(finished.kind_of(id));
        let spelled = walk.spells(kind_bits(kind)) == TextCarriage::Carries
            && (finished.form_of(id) == ElementForm::Token || finished.children_of(id).is_empty());
        let text = if spelled {
            match finished.decoded_of(id) {
                TokenText::Decoded(decoded) => <&str>::from(decoded).to_owned(),
                TokenText::AsWritten => {
                    let span = finished.span_of(id);
                    let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                    let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
                    source.get(start..end).unwrap_or_default().to_owned()
                }
            }
        } else {
            String::new()
        };
        tree_rows.push(vec![
            Cell::Node(u32::from(id)),
            Cell::Name(<&str>::from(kind_name(kind)).to_owned()),
            Cell::Name(text),
        ]);
        let parent = finished.parent_of(id);
        if parent != id {
            child_rows.push(vec![
                Cell::Node(u32::from(parent)),
                Cell::Node(u32::from(id)),
                Cell::Number(Integer::from(i64::from(u32::from(finished.ordinal_of(id))))),
            ]);
        }
    }
    Ok(OracleRows(vec![
        RelationRows {
            relation: Relation::SyntaxTree,
            rows: tree_rows,
        },
        RelationRows {
            relation: Relation::SyntaxChild,
            rows: child_rows,
        },
    ]))
}

/// Loads the pinned independent parse5 reference dump.
fn standard() -> Result<JsonValue, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/standard")
        .join("parse5.json");
    let raw = std::fs::read_to_string(&path)
        .map_err(|err| format!("read pinned standard dump {}: {err}", path.display()))?;
    serde_json::from_str(&raw).map_err(|err| format!("parse pinned reference JSON: {err}"))
}

/// Negative control: mutating an expected parse5 tree must be detected as a difference.
fn changed_reference() -> Result<String, String> {
    let source = "<p title='a'>";
    let rows = runtime_rows(source)?;
    let dump = standard()?;
    let Some(expected) = dump.get(source) else {
        return Ok("reference source is absent".to_owned());
    };
    let compare = library::oracle();
    if !compare(&rows, expected).is_empty() {
        return Ok("valid independent reference differs from runtime".to_owned());
    }
    let mut changed = expected.clone();
    if let Some(slot) = changed
        .get_mut(2)
        .and_then(|node| node.get_mut(0))
        .and_then(|node| node.get_mut(1))
    {
        *slot = JsonValue::String("changed document mode".to_owned());
    }
    if compare(&rows, &changed).is_empty() {
        Ok("corrupted reference was accepted".to_owned())
    } else {
        Ok("rejected".to_owned())
    }
}

/// Verifies every pinned document in `parse5.json` against the runtime adapter.
fn every_reference() -> Result<String, String> {
    let dump = standard()?;
    let Some(documents) = dump.as_object() else {
        return Ok("reference is not a document map".to_owned());
    };
    let compare = library::oracle();
    let mut failures = Vec::new();
    for (source, expected) in documents {
        let rows = runtime_rows(source)?;
        let errors = compare(&rows, expected);
        if !errors.is_empty() {
            failures.push(format!("{source:?}: {}", errors.join("; ")));
        }
    }
    if !failures.is_empty() {
        return Ok(format!(
            "{} differences: {}",
            failures.len(),
            failures.join("\n")
        ));
    }
    Ok(format!("{} trees", documents.len()))
}

/// Surface the recorded characters as a comment to identify the selected lexical projection.
struct CommentWriter;
impl super::writer::service::WriteLexical for CommentWriter {
    fn lexical(
        &self,
        tokens: &[super::types::RecordedToken],
        length: ryo_language::Offset,
        mut emit: impl FnMut(
            crate::domain::syntax::types::Kind,
            ryo_language::Offset,
            ryo_language::Offset,
        ),
    ) {
        use crate::domain::tokens::types::Token;
        let [token] = tokens else {
            panic!("expected one merged character token")
        };
        assert_eq!(token.kind, Token::Characters);
        assert_eq!(token.to, length);
        emit(
            crate::domain::syntax::types::Kind::Token(Token::Comment),
            token.from,
            token.to,
        );
    }
}

/// Select the alternate lexical writer at the parser adapter boundary.
fn selected_last_token() -> Result<String, String> {
    use crate::fixtures::contract::QuietKit;
    let parser = super::adapter::SyntaxSwcHtmlParserAdapter::new(
        QuietKit,
        CommentWriter,
        crate::SyntaxService::new(QuietKit),
        crate::domain::bases::service::BasesService::new(
            ryo_language::author::concepts::targets::service::TargetResolutionService::owned(
                QuietKit,
            ),
            ryo_language::TargetsService,
            QuietKit,
        ),
        ryo_language::SourceTextService::owned(QuietKit),
    );
    let elements = elements_of(&parser, "abc").map_err(|err| format!("walk failed: {err:?}"))?;
    let (token, text) = elements.last().expect("lexical leaf");
    assert_eq!(text, "abc");
    Ok(<&str>::from(kind_name(*token)).to_owned())
}
