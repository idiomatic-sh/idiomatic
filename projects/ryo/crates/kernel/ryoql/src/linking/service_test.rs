//! Linking names where a refusal is and which module an import reads, calling no parser.

use super::errors::LinkingError;
use super::service::{located, source_id};
use crate::ImportDeclaration;
use crate::{QuerySourceId, QuerySpan, WrittenLiteral, WrittenName};

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// An import of a module with an id.
    NamedModule,
    /// An import of a module whose id is blank.
    BlankModule,
    /// A refusal located in a source.
    LocatedRefusal,
}

/// The id of the module the import reads.
type Value = std::borrow::Cow<'static, str>;
type Failure = LinkingError;
/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn import(module: &str) -> ImportDeclaration {
    ImportDeclaration {
        alias: WrittenName::from(String::from("alias")),
        module: WrittenLiteral::from(String::from(module)),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let root = QuerySourceId::from(crate::QueryView::from("root"));
    match scenario {
        Scenario::NamedModule => {
            source_id(&root, &import("module")).map(|id| std::borrow::Cow::Owned(id.to_string()))
        }
        Scenario::BlankModule => {
            source_id(&root, &import(" ")).map(|id| std::borrow::Cow::Owned(id.to_string()))
        }
        Scenario::LocatedRefusal => Err(located(&root, fixture_span(), &[], "refused")),
    }
}

#[test]
fn an_import_reads_the_module_it_names() {
    assert_eq!(
        subject(Scenario::NamedModule).expect("original case succeeds"),
        std::borrow::Cow::Borrowed("module")
    );
}

#[test]
fn an_import_of_a_blank_module_id_is_refused_at_the_import() {
    let error = &subject(Scenario::BlankModule).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, message }
        if origin.span == fixture_span()
        && origin.trace.as_ref().is_empty()
        && crate::program::service::spelling(message) == "invalid module id: query source id is blank"
    ));
}

#[test]
fn a_located_refusal_keeps_its_source_span_and_message() {
    let error = &subject(Scenario::LocatedRefusal).expect_err("original case is refused");
    assert!(
        matches!(error, LinkingError::Located { origin, message } if origin.span == fixture_span() && <&str>::from(crate::ryo_ql_syntax::service::query_source_id_text(&origin.source_id)) == "root" && crate::program::service::spelling(message) == "refused")
    );
}

#[test]
fn nested_calls_append_both_sites_and_balance_failed_resolution() {
    let kit = instrumentation::recording::Recorder::default();
    let links = super::service::CallLinks::new(&kit);
    let root = QuerySourceId::from(crate::QueryView::from("root"));
    let parent = links
        .link_call(&root, &import("parent"), crate::cases::span(15, 20), &[])
        .expect("root import");
    let child = links
        .link_call(
            &parent.target,
            &import("child"),
            crate::cases::span(24, 27),
            &parent.trace,
        )
        .expect("child import");
    assert_eq!(child.trace.len(), 4);
    assert_eq!(&child.trace[..2], parent.trace.as_ref());
    assert_eq!(child.trace[2].span, fixture_span());
    assert_eq!(child.trace[3].span, crate::cases::span(24, 27));
    assert_eq!(child.trace[3].source_id, parent.target);
    assert_eq!(child.trace[3].target_id, child.target);
    let refusal = located(
        &child.target,
        fixture_span(),
        &child.trace,
        "nested refusal",
    );
    let LinkingError::Located { origin, .. } = refusal;
    let copy = origin.clone();
    assert_eq!(origin.trace.as_ref(), child.trace.as_ref());
    assert!(std::ptr::eq(origin.trace.as_ref(), copy.trace.as_ref()));
    assert!(matches!(
        links.link_call(&root, &import(" "), fixture_span(), &[]),
        Err(LinkingError::Located { .. })
    ));
    let snapshot = kit.snapshot().expect("balanced imported calls");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::linking::service::link_call"];
    assert_eq!(point.calls, 3);
}
