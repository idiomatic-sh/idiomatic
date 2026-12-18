//! Decode the frozen source walker trace and replay its recorded calls.

use instrumentation::Instruments;
use ryo_replay::{Capture, OracleChecks, ReplayError};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{
    ElementForm, EmbeddedMapping, EmbeddedText, Implied, SyntaxAcceptance,
};
use ryo_tree::trees::interface::TreesServicePort;

use serde::Deserialize;

/// Trace format, independent of the implementation's private table layout.
#[derive(Deserialize)]
pub(crate) struct Trace {
    /// Recorded UTF-8 file contents.
    pub source: String,
    /// Number of syntax kinds exported by the original walker.
    pub vocabulary: usize,
    /// Writer input in original parser order.
    pub events: Vec<Event>,
    /// Independent finished-tree answers in position order.
    pub elements: Vec<Element>,
    /// Recorded element, property number and spelling triples.
    pub properties: Vec<(u32, u16, String)>,
    /// Observed source offsets and independently computed places.
    pub places: Vec<(u32, Option<(u32, u32)>)>,
    /// Number of grammar nodes before deferred tokens.
    pub nodes: usize,
    /// Number of reports returned by the finished tree.
    pub errors: usize,
    /// Verdict returned by the reference parser.
    pub acceptance: String,
}

/// Public writer calls observed on this pinned file, in parser order.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Event {
    /// Set the parser verdict.
    Accept(String),
    /// Open a node at a source offset.
    Node(u16, u16, u32),
    /// Emit a token with both source offsets.
    Token(u16, u16, u32, u32),
    /// Close the current node.
    Leave(u32),
    /// Attach a text property to the current node.
    Property(u16, String),
    /// Open an embedded parse segment under a host node.
    Embed(u32, String, Option<u32>),
}

/// Fields captured independently by interrogating build 139's finished `NodeTable`.
#[derive(Deserialize, Eq, PartialEq)]
pub(crate) struct Element(
    pub u16,
    pub u16,
    pub u32,
    pub u32,
    pub u32,
    pub u32,
    pub u32,
    pub bool,
    pub Option<String>,
    pub Vec<u32>,
    pub bool,
);

/// Parse a recorded syntax acceptance verdict.
pub(crate) fn parse_acceptance(status: &str) -> Result<SyntaxAcceptance, ReplayError> {
    match status {
        "Accepted" => Ok(SyntaxAcceptance::Accepted),
        "Undetermined" => Ok(SyntaxAcceptance::Undetermined),
        "Rejected" => Ok(SyntaxAcceptance::Rejected),
        other => Err(ReplayError::new(format!(
            "unsupported writer acceptance {other:?} in tree trace"
        ))),
    }
}

impl Trace {
    /// Decode a digest-verified recording, rejecting unfamiliar event meanings.
    pub(crate) fn load(capture: &Capture) -> Result<Self, ReplayError> {
        let body = capture
            .only_input()?
            .strip_prefix(b"RYOTREE1")
            .ok_or_else(|| ReplayError::new("invalid tree capture header"))?;
        let trace: Self =
            serde_json::from_slice(body).map_err(|error| ReplayError::new(error.to_string()))?;
        let _verdict = parse_acceptance(&trace.acceptance)?;
        for event in &trace.events {
            if let Event::Accept(status) = event {
                let _event_verdict = parse_acceptance(status)?;
            }
        }
        Ok(trace)
    }
}

/// Replay exactly the caller-supplied inputs; expected results live in separate trace sections.
pub(crate) fn walk(tree: &mut impl TreeReadServicePort, vocabulary: usize, events: &[Event]) {
    let sink = tree.writer(Count::from(vocabulary));
    emit(sink, events);
    let _complete = sink.finished();
}

/// Emit the original parser traversal before field classification or finalization.
pub(crate) fn emit(sink: &mut impl TreeEventsServicePort, events: &[Event]) {
    for event in events {
        match event {
            Event::Accept(status) => {
                let acceptance = match status.as_str() {
                    "Accepted" => SyntaxAcceptance::Accepted,
                    "Rejected" => SyntaxAcceptance::Rejected,
                    _ => SyntaxAcceptance::Undetermined,
                };
                sink.set_syntax_acceptance(acceptance);
            }
            Event::Node(kind, field, start) => {
                sink.enter_node((*kind).into(), (*field).into(), (*start).into());
            }
            Event::Token(kind, field, start, end) => sink.token(
                (*kind).into(),
                (*field).into(),
                (*start).into(),
                (*end).into(),
            ),
            Event::Leave(end) => sink.leave_node((*end).into()),
            Event::Property(id, text) => sink.node_property((*id).into(), text.as_str().into()),
            Event::Embed(host, text, base) => {
                let mapping = base.map_or(EmbeddedMapping::WholeHost, |offset| {
                    EmbeddedMapping::Exact(offset.into())
                });
                let _root = sink.embed(
                    (*host).into(),
                    EmbeddedText {
                        text: text.as_str().into(),
                        mapping,
                    },
                );
            }
        }
    }
}

/// Restore a complete tree outside the measured interval.
pub(crate) fn restored<F>(trace: &Trace, trees: &F) -> F::File
where
    F: TreesServicePort,
{
    let mut tree = trees.empty();
    walk(&mut tree, trace.vocabulary, &trace.events);
    tree
}

/// Read every scalar tree column and ordered child list through the public contract.
pub(crate) fn read(
    tree: &impl TreeReadServicePort,
    id: Position,
) -> (u16, u16, u32, u32, u32, u32, u32, bool, Vec<u32>, bool) {
    let span = tree.span_of(id);
    (
        tree.kind_of(id).into(),
        tree.field_of(id).into(),
        tree.parent_of(id).into(),
        tree.ordinal_of(id).into(),
        span.start.into(),
        span.end.into(),
        tree.subtree_end_of(id).into(),
        tree.form_of(id) == ElementForm::Token,
        tree.children_of(id)
            .iter()
            .copied()
            .map(u32::from)
            .collect(),
        tree.implied_of(id) == Implied::Yes,
    )
}

/// Attach a named reference comparison to the sample.
pub(crate) fn check(checks: &mut OracleChecks, name: &'static str, matched: bool) {
    checks.check(
        name,
        matched
            .then_some(())
            .ok_or_else(|| ReplayError::new(format!("reference mismatch for {name}"))),
    );
}

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}
