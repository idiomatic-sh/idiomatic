//! The `swc_html_parser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::{kind_bits, kind_name, kind_of};
use crate::fixtures::contract::{Cell, OracleRows, QuietKit, RelationRows};
use crate::fixtures::contracts::{syntax, walk};
use crate::outbound::syntax::fixtures::contract::read;
use crate::outbound::syntax::fixtures::contract::{check, elements_of, request};
use crate::outbound::syntax::fixtures::library;
use ryo_language::{
    Count, ElementForm, Fillers as _, Integer, Position, Relation, TextCarriage, TokenText,
    TreeRead as _, TreeText as _,
};
use serde_json::Value as JsonValue;

/// Scenarios exercising `SyntaxSwcHtmlParserAdapter`.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// Empty HTML document yields implied html/head/body elements.
    Empty,
    /// Single character yields both native text node and lexical characters token.
    Text,
    /// Negative control: mutating an independent parse5 reference tree must be rejected.
    ChangedReference,
    /// Every pinned document in `tests/fixtures/standard/parse5.json` matches the independent oracle.
    EveryReference,
}

/// Directory of the independent parse5 corpus.
const STANDARD: &str = "tests/fixtures/standard";
/// Case value type.
type Value = String;
/// Case failure type.
type Failure = String;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_pinned_document_including_invalid_html_matches_parse5"),
        word: Word::Succeeds,
        input: || Input::EveryReference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_changed_independent_dom_is_a_difference"),
        word: Word::Succeeds,
        input: || Input::ChangedReference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_document_contains_its_implied_html_head_and_body"),
        word: Word::Succeeds,
        input: || Input::Empty,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("native_text_and_lexical_characters_are_both_preserved"),
        word: Word::Succeeds,
        input: || Input::Text,
        expect: Expect::Value(String::new()),
    },
];

/// Runs one `swc_html_parser` adapter scenario.
fn subject(input: Input) -> Result<Value, Failure> {
    let (actual, expected) = match input {
        Input::Empty => {
            let shown = elements_of(&syntax(), QuietKit, "")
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
        Input::Text => {
            let shown = elements_of(&syntax(), QuietKit, "a")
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
        Input::ChangedReference => (changed_reference()?, "rejected"),
        Input::EveryReference => (every_reference()?, "135 trees"),
    };
    assert_eq!(
        actual, expected,
        "swc_html_parser adapter scenario mismatch"
    );
    Ok(String::new())
}

#[test]
fn succeeds() {
    selected_targets();
    parser_uses_the_selected_source_reader();
    check(&syntax());
    run(CASES, Word::Succeeds, subject);
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    read(
        &syntax(),
        builder,
        &request("bad.html", b"<p>\xc3\xa9\xfftail"),
    )
    .expect("the valid prefix is parsed");
    let built = ryo_language::TreeRead::finished(builder).as_ref();
    let names = (0..u32::try_from(usize::from(ryo_language::FileSummary::from(built).elements))
        .expect("small test tree"))
        .map(|at| {
            <&str>::from(kind_name(kind_of(
                ryo_language::Element::from((built, Position::from(at))).kind,
            )))
        })
        .collect::<Vec<_>>();
    assert!(
        names.ends_with(&["start-tag", "characters", "error"]),
        "{names:?}"
    );
    let error = ryo_language::FileDiagnostics::from(built)
        .find(|each| <&str>::from(each.message) == super::constants::NOT_UTF8)
        .expect("invalid source suffix");
    assert_eq!((u32::from(error.start), u32::from(error.end)), (5, 10));
}

/// Projects `syntax_tree` and `syntax_child` rows directly from the `FileColumns` built by `SyntaxSwcHtmlParserAdapter`.
fn runtime_rows(source: &str) -> Result<OracleRows, String> {
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    read(&syntax(), builder, &request("a.html", source.as_bytes()))
        .map_err(|err| format!("adapter walk failed: {err:?}"))?;
    let published = ryo_language::TreeRead::finished(builder);
    let finished = published.as_ref();
    let count = u32::try_from(usize::from(
        ryo_language::FileSummary::from(finished).elements,
    ))
    .unwrap_or(u32::MAX);
    let mut tree_rows = Vec::new();
    let mut child_rows = Vec::new();
    let walk = walk();
    for id in (0_u32..count).map(Position::from) {
        let kind = kind_of(ryo_language::Element::from((finished, id)).kind);
        let spelled = walk.spells(kind_bits(kind)) == TextCarriage::Carries
            && (published.form_of(id) == ElementForm::Token
                || ryo_language::Element::from((finished, id))
                    .children
                    .is_empty());
        let text = if spelled {
            match published.decoded_of(id) {
                TokenText::Decoded(decoded) => <&str>::from(decoded).to_owned(),
                TokenText::AsWritten => {
                    let span = ryo_language::Element::from((finished, id)).span;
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
        let parent = ryo_language::Element::from((finished, id)).parent;
        if parent != id {
            child_rows.push(vec![
                Cell::Node(u32::from(parent)),
                Cell::Node(u32::from(id)),
                Cell::Number(Integer::from(i64::from(u32::from(
                    ryo_language::Element::from((finished, id)).ordinal,
                )))),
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
        .join(STANDARD)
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

/// Verify the injected reader independently of the parser timer.
fn parser_uses_the_selected_source_reader() {
    use crate::domain::syntax::types::Kind;
    use crate::domain::tokens::types::Token;
    use crate::inbound::use_cases::walk::fixtures::CountingKit;
    use std::sync::atomic::Ordering;

    let kit = CountingKit {
        selected: Some("language.source.prefix".into()),
        ..CountingKit::default()
    };
    let plain = super::factory::new(
        kit.clone(),
        crate::domain::bases::factory::new(
            kit.clone(),
            ryo_language::TargetsService,
            ryo_language::author::concepts::targets::service::TargetResolutionService::owned(
                kit.clone(),
            ),
        ),
        ryo_language::LosslessTreesService,
    );
    let input = "<p>café</p>";
    let expected = [
        (Token::StartTag, "<p>"),
        (Token::Characters, "café"),
        (Token::EndTag, "</p>"),
    ];
    let tokens = |elements: &[(Kind, String)]| {
        let actual = elements
            .iter()
            .filter_map(|(kind, text)| {
                if let Kind::Token(token) = kind {
                    Some((*token, text.as_str()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    };
    let baseline = elements_of(&plain, kit.clone(), input).expect("parse with plain source reader");
    tokens(&baseline);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);

    let measured = super::factory::new(
        kit.clone(),
        crate::domain::bases::factory::new(
            kit.clone(),
            ryo_language::TargetsService,
            ryo_language::author::concepts::targets::service::TargetResolutionService::owned(
                kit.clone(),
            ),
        ),
        ryo_language::SourceTextService::owned(kit.clone()),
    );
    let actual =
        elements_of(&measured, kit.clone(), input).expect("parse with measured source reader");
    tokens(&actual);
    assert_eq!(actual, baseline);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
}

/// A caller-selected resolver that checks the document base before handling targets.
#[derive(Clone, Copy)]
struct Outside(Option<&'static str>);

impl crate::domain::bases::interface::ReadBase for Outside {
    fn based<'a>(
        &self,
        file: ryo_language::SourcePath<'a>,
        href: Option<ryo_language::WrittenTarget<'_>>,
    ) -> crate::domain::bases::types::Targeting<'a> {
        assert_eq!(href.map(|value| <&str>::from(value.0)), self.0);
        crate::domain::bases::types::Targeting {
            file,
            base: crate::domain::bases::types::Base::Outside,
        }
    }
}

impl crate::domain::bases::interface::BasesServicePort for Outside {
    fn resolved<'a>(
        &self,
        at: &crate::domain::bases::types::Targeting<'_>,
        written: ryo_language::WrittenTarget<'a>,
        whose: crate::domain::bases::types::Whose,
        scratch: &'a mut crate::domain::bases::types::UrlBuffer,
    ) -> ryo_language::NameText<'a> {
        assert_eq!(at.base, crate::domain::bases::types::Base::Outside);
        scratch.0.clear();
        scratch.0.push_str(match whose {
            crate::domain::bases::types::Whose::Base => "base/",
            crate::domain::bases::types::Whose::Other => "outside/",
        });
        scratch.0.push_str(<&str>::from(written.0));
        ryo_language::NameText::from(scratch.0.as_str())
    }
}

/// Check nested targets, then reuse the scratch buffer for a shorter URL in a template.
fn selected_targets() {
    check_targets(
        None,
        b"<a href=' link '><img src='image'></a>",
        &["outside/link", "outside/image"],
    );
    check_targets(
        Some("assets/"),
        b"<base href='assets/'><a href='long-name.html'></a><template><img src='i'></template>",
        &["base/assets/", "outside/long-name.html", "outside/i"],
    );
}

fn check_targets(base: Option<&'static str>, source: &[u8], expected: &[&str]) {
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::{constants::TARGET_PROPERTY, types::Kind};
    use ryo_language::{FileTrees as _, NameText, PropertyText, TreeLookup as _};
    let parser = super::factory::new(QuietKit, Outside(base), ryo_language::LosslessTreesService);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let mut tree = trees.empty();
    let builder = tree.writer(Count::from(64_usize));
    read(&parser, builder, &request("site.html", source)).expect("parse nested URLs");
    let published = builder.finished();
    let table = published.as_ref();
    let targets = table[kind_bits(Kind::Node(Node::Attribute))]
        .iter()
        .map(|&id| trees.lookup().property_of(table, id, TARGET_PROPERTY))
        .collect::<Vec<_>>();
    assert_eq!(
        targets,
        expected
            .iter()
            .map(|&target| PropertyText::Recorded(NameText::from(target)))
            .collect::<Vec<_>>()
    );
}
