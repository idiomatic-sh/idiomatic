//! Unit tests for the `walked_values` domain service.

use super::interface::WalkedValues as _;
use super::service::WalkedValuesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TextBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Defined, Kind, Reference, Wording};
use crate::fixtures::contracts::syntax;
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{Count, SourcePath};

/// Scenarios exercising `WalkedValuesService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Extracts section title and prose run with inline code masked.
    SectionAndProse,
    /// Identifies URL-valued attributes as references.
    UrlReference,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Unused failure type for infallible cases.
type Failure = ();

/// Case table for `walked_values`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("extracts_section_title_and_prose_run"),
        word: Word::Succeeds,
        input: || Scenario::SectionAndProse,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("classifies_href_on_anchor_as_url_reference"),
        word: Word::Succeeds,
        input: || Scenario::UrlReference,
        expect: Expect::Value("url"),
    },
];

/// Runs one `walked_values` scenario.
fn subject(scenario: Scenario) -> Value {
    let view = FileViewService::new(
        ryo_language::CellsService,
        crate::fixtures::contract::QuietKit,
        crate::domain::syntax::service::SyntaxService::new(crate::fixtures::contract::QuietKit),
    );
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut writer = ryo_language::writer(&mut tree, Count::from(64_usize));
    let walked = syntax().read(
        SyntaxSource(b"<section id=\"s\"><h1>Hello  <span>world</span></h1><p>Read <code>x</code> <a href=\"a.html\">now</a>.</p></section>"),
        SourcePath::from("doc.html"),
        &mut writer,
    );
    assert_eq!(walked, Ok(()), "swc_html_parser walk must succeed");
    let finished = ryo_language::finished(&mut writer);
    let values = WalkedValuesService::new(
        view.clone(),
        crate::fixtures::contract::QuietKit,
        crate::domain::syntax::service::SyntaxService::new(crate::fixtures::contract::QuietKit),
    );
    match scenario {
        Scenario::SectionAndProse => {
            let mut scratch = TextBuffer::default();
            let mut saw_title = false;
            let mut saw_prose = false;
            for at in view.elements(finished) {
                if let Defined::Section(heading) = values.defined(finished, at) {
                    values.section_name_into(finished, heading, &mut scratch);
                    if scratch.0 == "Hello world" {
                        saw_title = true;
                    }
                }
                if view.kind(finished, at) == Kind::Node(Node::Element)
                    && values.run_words(finished, at) == Wording::Words
                {
                    values.run_name_into(finished, at, &mut scratch);
                    if scratch.0 == "Read now." {
                        saw_prose = true;
                    }
                }
            }
            if saw_title && saw_prose {
                "ok"
            } else {
                "mismatch"
            }
        }
        Scenario::UrlReference => {
            let found = view.elements(finished).any(|at| {
                view.kind(finished, at) == Kind::Node(Node::Attribute)
                    && values.reference(finished, at) == Reference::Url
            });
            if found { "url" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
