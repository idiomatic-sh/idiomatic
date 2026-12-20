//! The `swc_html_parser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::bases::interface::BasesServicePort;
use crate::domain::bases::types::{Base, BaseHref, LinkTarget, Targeting, Whose};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::TARGET_PROPERTY;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{Cell, OracleRows, QuietKit, RelationRows};
use crate::fixtures::contracts;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::library;
use ryo_language::Count;
use ryo_language::DiagnosticRows as FileDiagnostics;
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::PropertyText;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TokenText;
use ryo_language::TreeLookupServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::targets::types::ResolvedTarget;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use serde_json::Value as JsonValue;
use std::path::Path;
use std::sync::atomic::Ordering;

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
            let shown = crate::outbound::syntax::fixtures::contract::elements_of(
                &contracts::syntax(),
                QuietKit,
                "",
            )
            .map_err(|err| format!("walk failed: {err:?}"))?
            .iter()
            .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)))
            .collect::<Vec<_>>()
            .join(" ");
            (
                shown,
                "source-file document document-mode element name namespace element name namespace element name namespace",
            )
        }
        Input::Text => {
            let shown = crate::outbound::syntax::fixtures::contract::elements_of(
                &contracts::syntax(),
                QuietKit,
                "a",
            )
            .map_err(|err| format!("walk failed: {err:?}"))?
            .iter()
            .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)))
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

fn projects_only_requested_tokens_across_files() {
    crate::outbound::syntax::fixtures::contract::check_projection(&contracts::syntax());
}

#[test]
fn succeeds() {
    projects_only_requested_tokens_across_files();
    selected_targets();
    parser_uses_the_selected_source_reader();
    crate::outbound::syntax::fixtures::contract::check(&contracts::syntax());
    cases::run(CASES, Word::Succeeds, subject);
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &contracts::syntax(),
        builder,
        &crate::outbound::syntax::fixtures::contract::request("bad.html", b"<p>\xc3\xa9\xfftail"),
    )
    .expect("the valid prefix is parsed");
    let built = TreeRead::finished(builder).as_ref();
    let names = (0..u32::try_from(usize::from(FileSummary::from(built).elements))
        .expect("small test tree"))
        .map(|at| {
            <&str>::from(syntax_types::kind_name(syntax_types::kind_of(
                Element::from((built, Position::from(at))).kind,
            )))
        })
        .collect::<Vec<_>>();
    assert!(
        names.ends_with(&["start-tag", "characters", "error"]),
        "{names:?}"
    );
    let error = FileDiagnostics::from(built)
        .find(|each| <&str>::from(each.message) == super::constants::NOT_UTF8)
        .expect("invalid source suffix");
    assert_eq!((u32::from(error.start), u32::from(error.end)), (5, 10));
}

/// Projects `syntax_tree` and `syntax_child` rows directly from the `FileColumns` built by `SyntaxSwcHtmlParserAdapter`.
fn runtime_rows(source: &str) -> Result<OracleRows, String> {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &contracts::syntax(),
        builder,
        &crate::outbound::syntax::fixtures::contract::request("a.html", source.as_bytes()),
    )
    .map_err(|err| format!("adapter walk failed: {err:?}"))?;
    let published = TreeRead::finished(builder);
    let finished = published.as_ref();
    let count =
        u32::try_from(usize::from(FileSummary::from(finished).elements)).unwrap_or(u32::MAX);
    let mut tree_rows = Vec::new();
    let mut child_rows = Vec::new();
    let walk = contracts::walk();
    for id in (0_u32..count).map(Position::from) {
        let kind = syntax_types::kind_of(Element::from((finished, id)).kind);
        let spelled = walk.spells(syntax_types::kind_bits(kind)) == TextCarriage::Carries
            && (published.form_of(id) == ElementForm::Token
                || Element::from((finished, id)).children.is_empty());
        let text = if spelled {
            match published.decoded_of(id) {
                TokenText::Decoded(decoded) => <&str>::from(decoded).to_owned(),
                TokenText::AsWritten => {
                    let span = Element::from((finished, id)).span;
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
            Cell::Name(<&str>::from(syntax_types::kind_name(kind)).to_owned()),
            Cell::Name(text),
        ]);
        let parent = Element::from((finished, id)).parent;
        if parent != id {
            child_rows.push(vec![
                Cell::Node(u32::from(parent)),
                Cell::Node(u32::from(id)),
                Cell::Number(Integer::from(i64::from(u32::from(
                    Element::from((finished, id)).ordinal,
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
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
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
    let kit = CountingKit {
        selected: Some("language.source.prefix".into()),
        ..CountingKit::default()
    };
    let plain = super::factory::new(
        kit.clone(),
        crate::domain::bases::factory::new(
            kit.clone(),
            ryo_language::author::concepts::targets::factory::new(QuietKit),
            ryo_language::author::concepts::targets::factory::new(kit.clone()),
        ),
        wiring::source(QuietKit),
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
    let baseline =
        crate::outbound::syntax::fixtures::contract::elements_of(&plain, kit.clone(), input)
            .expect("parse with plain source reader");
    tokens(&baseline);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);

    let reader = CountingKit {
        selected: Some("language.source.prefix".into()),
        ..CountingKit::default()
    };
    let measured = super::factory::new(
        kit.clone(),
        crate::domain::bases::factory::new(
            kit.clone(),
            ryo_language::author::concepts::targets::factory::new(QuietKit),
            ryo_language::author::concepts::targets::factory::new(kit.clone()),
        ),
        wiring::source(reader.clone()),
    );
    let actual =
        crate::outbound::syntax::fixtures::contract::elements_of(&measured, kit.clone(), input)
            .expect("parse with measured source reader");
    tokens(&actual);
    assert_eq!(actual, baseline);
    assert_eq!(reader.enters.load(Ordering::Relaxed), 1);
    assert_eq!(reader.leaves.load(Ordering::Relaxed), 1);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);
}

/// A caller-selected resolver that checks the document base before handling targets.
#[derive(Clone, Copy)]
struct Outside(Option<&'static str>);

impl BasesServicePort for Outside {
    fn based<'a>(&self, file: SourcePath<'a>, href: BaseHref<'_>) -> Targeting<'a> {
        let actual = match href {
            BaseHref::Declared(value) => Some(<&str>::from(value.0)),
            BaseHref::Absent => None,
        };
        assert_eq!(actual, self.0);
        Targeting {
            file,
            base: Base::Outside,
        }
    }

    fn resolved<'a>(
        &self,
        at: &Targeting<'_>,
        written: WrittenTarget<'a>,
        whose: Whose,
    ) -> LinkTarget<'a> {
        assert_eq!(at.base, Base::Outside);
        let mut target = String::from(match whose {
            Whose::Base => "base/",
            Whose::Other => "outside/",
        });
        target.push_str(<&str>::from(written.0));
        LinkTarget::Resolved(ResolvedTarget::from(target))
    }
}

/// Check nested targets and a shorter URL in a template.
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
    let parser = super::factory::new(QuietKit, Outside(base), wiring::source(QuietKit));
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let mut tree = trees.empty();
    let builder = tree.writer(Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &parser,
        builder,
        &crate::outbound::syntax::fixtures::contract::request("site.html", source),
    )
    .expect("parse nested URLs");
    let published = builder.finished();
    let table = published.as_ref();
    let targets = table[syntax_types::kind_bits(Kind::Node(Node::Attribute))]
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
