//! Unlocated and implied nodes retain distinct spans.
use super::super::super::interface::TreeReadServicePort;
use crate::numbering::interface::NumberingServicePort;
use crate::numbering::types::{ActiveNode, StagedToken};
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_read::types::*;
use crate::trees::interface::TreesServicePort as _;
use instrumentation::Off;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::types::{ByteSpan, Count, Offset, Position};
use std::fmt::{Display, Error, Formatter, Result as FmtResult};
use std::sync::{Arc, Mutex};
struct Failing;
impl Display for Failing {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("partial")?;
        Err(Error)
    }
}
fn check(service: &mut impl TreeReadServicePort, staged: &TokenLog) {
    let _sink = service.writer(8.into());
    let root = Position::from(0);
    let child = Position::from(1);
    let one = Count::from(1);
    assert_ne!(service.element_count(), one);
    service.enter_node(1.into(), 0.into(), 0.into());
    assert_eq!(service.element_count(), one);
    let prop = PropertyId::from(7);
    let recorded = PropertyText::Recorded("first".into());
    assert_ne!(service.property_of(root, prop), recorded);
    service.node_property(prop, "first".into());
    assert_eq!(service.property_of(root, prop), recorded);
    assert_eq!(
        service.node_property_fmt(prop, format_args!("{Failing}")),
        Err(Error)
    );
    assert_eq!(
        service.node_property_fmt(prop, format_args!("value {}", 2_u16)),
        Ok(())
    );
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode("code"),
    };
    assert_ne!(service.syntax_error_count(), one);
    service.diagnose(0.into(), 1.into(), "bad".into());
    assert_eq!(service.syntax_error_count(), one);
    let two = Count::from(2);
    assert_ne!(service.syntax_error_count(), two);
    service.diagnose_with_metadata(0.into(), 1.into(), "detail".into(), meta);
    assert_eq!(service.syntax_error_count(), two);
    let rejected = SyntaxAcceptance::Rejected;
    assert_ne!(service.acceptance_of(), rejected);
    service.set_syntax_acceptance(rejected);
    assert_eq!(service.acceptance_of(), rejected);
    let implied = Implied::Yes;
    assert_ne!(service.implied_of(child), implied);
    service.enter_implied_node(2.into(), 0.into());
    assert_eq!(service.implied_of(child), implied);
    service.leave_node(0.into());
    let unlocated = Position::from(2);
    let absent = ByteSpan::NO_SPAN;
    assert_ne!(service.span_of(unlocated), absent);
    service.enter_unlocated_node(3.into(), 0.into());
    assert_eq!(service.span_of(unlocated), absent);
    service.leave_node(0.into());
    verify_count(service, 3.into());
    let decoded = [expected_token(4.into(), 0.into(), 0.into())];
    assert_ne!(staged.tokens(), decoded);
    service.decoded_token(4.into(), 0.into(), 0.into(), 1.into(), "a".into());
    assert_eq!(staged.tokens(), decoded);
    service.leave_node(1.into());
    verify_count(service, 4.into());
    assert_eq!(
        service.embed(
            root,
            EmbeddedText {
                text: "a".into(),
                mapping: EmbeddedMapping::Exact(0.into())
            }
        ),
        EmbeddedRoot(4.into())
    );
    service.enter_node(5.into(), 0.into(), 0.into());
    service.enter_node(6.into(), 0.into(), 0.into());
    let embedded_child = Position::from(5);
    let span = ByteSpan {
        start: 0.into(),
        end: 1.into(),
    };
    assert_ne!(service.span_of(embedded_child), span);
    service.leave_node(1.into());
    assert_eq!(service.span_of(embedded_child), span);
    verify_count(service, 6.into());
    let pending = [decoded[0], expected_token(2.into(), 4.into(), 0.into())];
    assert_ne!(staged.tokens(), pending);
    service.token(2.into(), 0.into(), 0.into(), 1.into());
    assert_eq!(staged.tokens(), pending);
    service.leave_node(1.into());
    verify_count(service, 7.into());
    let _read = service.finished();
    assert_eq!(
        (
            service.form_of(6.into()),
            service.decoded_of(3.into()),
            service.ordinal_of(3.into()),
            service.ordinal_of(6.into()),
        ),
        (
            ElementForm::Token,
            TokenText::Decoded("a".into()),
            2.into(),
            1.into(),
        )
    );
}
#[test]
fn unlocated_and_implied_nodes_retain_distinct_spans() {
    let staged = TokenLog::default();
    check(
        &mut super::super::super::factory::new(
            Off,
            RecordingNumbering::new(&staged, crate::numbering::factory::new(Off)),
            crate::tree_lookup::factory::new(
                Off,
                ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
                crate::numbering::factory::new(Off),
                crate::tree_text::factory::new(Off),
            ),
            crate::tree_write::factory::new(Off),
        ),
        &staged,
    );
}

#[test]
fn closing_a_node_without_a_token_keeps_the_same_length() {
    let mut file = crate::tree_write::service_test::trees(Off).empty();
    let service = file.writer(8.into());
    service.enter_node(1.into(), 0.into(), 0.into());
    assert_eq!(service.element_count(), 1.into());
    service.leave_node(1.into());
    assert_eq!(service.element_count(), 1.into());
}

/// Observe the actual pending entry before closing its segment assigns final positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TokenObservation {
    kind: KindBits,
    field: FieldCode,
    parent: Position,
    slot: Position,
    span: ByteSpan,
}

#[derive(Clone, Default)]
struct TokenLog(Arc<Mutex<Vec<TokenObservation>>>);

impl TokenLog {
    fn tokens(&self) -> Vec<TokenObservation> {
        self.0.lock().expect("read staged tokens").clone()
    }
}

#[derive(Clone)]
struct RecordingNumbering<N> {
    log: TokenLog,
    numbering: N,
}

impl<N> RecordingNumbering<N> {
    fn new(log: &TokenLog, numbering: N) -> Self {
        Self {
            log: log.clone(),
            numbering,
        }
    }
}

impl<N: NumberingServicePort> NumberingServicePort for RecordingNumbering<N> {
    fn stage(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> StagedToken {
        let parent = self.numbering.open_node();
        let outcome = self.numbering.stage(columns, kind, field, start, end);
        if let (ActiveNode::Open(parent), StagedToken::Pending(slot)) = (parent, outcome) {
            self.log
                .0
                .lock()
                .expect("record staged token")
                .push(TokenObservation {
                    kind,
                    field,
                    parent,
                    slot,
                    span: ByteSpan { start, end },
                });
        }
        outcome
    }
    fn attach(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
    ) {
        self.numbering.attach(columns, kind, field, start);
    }
    fn close(&mut self, columns: &mut FileColumns, end: Offset) {
        self.numbering.close(columns, end);
    }
    fn project(&mut self, columns: &FileColumns, token: TokenProjection<'_>) -> Position {
        self.numbering.project(columns, token)
    }
    fn fill_tokens(&mut self, columns: &mut FileColumns) {
        self.numbering.fill_tokens(columns);
    }
    fn reset(&mut self, columns: &mut FileColumns) {
        self.numbering.reset(columns);
    }
    fn enable_structure(&mut self) {
        self.numbering.enable_structure();
    }
    fn begin_embedded(&mut self, host: Position, mapping: EmbeddedMapping, root: Position) {
        self.numbering.begin_embedded(host, mapping, root);
    }
    fn open_node(&self) -> ActiveNode {
        self.numbering.open_node()
    }
    fn cursor(&self) -> Offset {
        self.numbering.cursor()
    }
    fn embedded(&self) -> Presence {
        self.numbering.embedded()
    }
    fn trim(&mut self, columns: &mut FileColumns) {
        self.numbering.trim(columns);
    }
    fn kinds<'a>(&self, set: &'a KindsPresent) -> impl Iterator<Item = KindBits> + 'a {
        self.numbering.kinds(set)
    }
    fn presence_of(&self, set: &KindsPresent, kind: KindBits) -> Presence {
        self.numbering.presence_of(set, kind)
    }
    fn intersects(&self, set: &KindsPresent, clause: &KindsPresent) -> Presence {
        self.numbering.intersects(set, clause)
    }
    fn publish(&mut self, columns: &mut FileColumns) -> Count {
        self.numbering.publish(columns)
    }
}

fn verify_count(service: &impl TreeReadServicePort, count: Count) {
    assert_eq!(service.element_count(), count);
}

fn expected_token(kind: KindBits, parent: Position, slot: Position) -> TokenObservation {
    TokenObservation {
        kind,
        field: FieldCode::NO_FIELD,
        parent,
        slot,
        span: ByteSpan {
            start: 0.into(),
            end: 1.into(),
        },
    }
}
