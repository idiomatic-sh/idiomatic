//! Shared arena builder and storage constructor for Markdown AST construction passes.

use super::super::schemas;
#[cfg(test)]
use super::super::types::StepCount;
use super::super::types::{
    MdNode, MdNodeRecord, MdSlice, MdSource, MdStorage, MdTextBuffer, NodeLink, NumericFact,
    OpenFrame, PlainTextBuffer, ReadCount, SourceLen, TextBytePos, TextRange, VerbatimMode,
};
use crate::domain::nodes::types::Node;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, FieldCode, Offset};

/// Construct an empty worker-local Markdown parse arena.
pub(in super::super) fn empty_storage() -> MdStorage {
    MdStorage {
        nodes: Vec::new(),
        text_buf: MdTextBuffer(String::new()),
        open_stack: Vec::new(),
        verbatim_spans: Vec::new(),
        link_ref_counts: FxHashMap::with_hasher(FxBuildHasher),
        footnote_ref_counts: FxHashMap::with_hasher(FxBuildHasher),
        link_defs: Vec::new(),
        #[cfg(test)]
        link_def_steps: StepCount(0_usize),
    }
}

/// Construct a default `MdNodeRecord` with no children, tokens, or optional facts.
#[inline]
pub(super) const fn empty_record(kind: Node, field: FieldCode, span: ByteSpan) -> MdNodeRecord {
    MdNodeRecord {
        kind,
        field,
        span,
        operator: NodeOperator::Absent,
        static_name: TextRange::Absent,
        decoded_text: TextRange::Absent,
        qualified_name: TextRange::Absent,
        numeric_value: NumericFact::Absent,
        binding_reads: ReadCount::Absent,
        first_child: NodeLink::None,
        last_child: NodeLink::None,
        prev_sibling: NodeLink::None,
        next_sibling: NodeLink::None,
    }
}

/// Stateful arena builder consuming `pulldown-cmark` `(Event, Range<usize>)` pairs in one pass.
pub(super) struct ArenaBuilder<'a> {
    /// Reusable worker arena.
    pub(super) storage: &'a mut MdStorage,
    /// Borrowed UTF-8 Markdown source after optional BOM.
    pub(super) source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub(super) bom: Offset,
    /// Current verbatim-leaf nesting state.
    pub(super) verbatim: VerbatimMode,
}

impl ArenaBuilder<'_> {
    /// Initialize root `Document` node at index `0`.
    pub(super) fn prepare_root(&mut self, full_len: SourceLen) {
        let root_span = ByteSpan {
            start: Offset::from(0_u32),
            end: full_len.0,
        };
        let root = MdNode(0_u32);
        self.storage
            .nodes
            .push(empty_record(Node::Document, FieldCode::NO_FIELD, root_span));
        self.storage.open_stack.push(OpenFrame {
            node: root,
            kind: Node::Document,
            plain_text: PlainTextBuffer(String::new()),
        });
    }

    /// Intern `text` into `storage.text_buf` and return its compact `TextRange`.
    pub(super) fn intern(&mut self, text: MdSlice<'_>) -> TextRange {
        let start = schemas::checked_u32(self.storage.text_buf.0.len());
        self.storage.text_buf.0.push_str(text.0);
        let end = schemas::checked_u32(self.storage.text_buf.0.len());
        TextRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }

    /// Intern `text` ASCII-lowercased in place into `storage.text_buf` without temporary allocation.
    pub(super) fn intern_ascii_lowercase(&mut self, text: MdSlice<'_>) -> TextRange {
        let start_usize = self.storage.text_buf.0.len();
        let start = schemas::checked_u32(start_usize);
        self.storage.text_buf.0.push_str(text.0);
        if let Some(appended) = self.storage.text_buf.0.get_mut(start_usize..) {
            appended.make_ascii_lowercase();
        }
        let end = schemas::checked_u32(self.storage.text_buf.0.len());
        TextRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }

    /// Append a new `MdNodeRecord` as the last child of `parent` and return its handle.
    pub(super) fn push_child(&mut self, parent: MdNode, record: MdNodeRecord) -> MdNode {
        let idx = schemas::checked_u32(self.storage.nodes.len());
        let child = MdNode(idx);
        let mut rec = record;
        let parent_idx = schemas::u32_to_usize(parent.0);
        let prev = if let Some(parent_rec) = self.storage.nodes.get(parent_idx) {
            parent_rec.last_child
        } else {
            NodeLink::None
        };
        rec.prev_sibling = prev;
        self.storage.nodes.push(rec);

        if let NodeLink::Node(prev_node) = prev
            && let Some(prev_rec) = self
                .storage
                .nodes
                .get_mut(schemas::u32_to_usize(prev_node.0))
        {
            prev_rec.next_sibling = NodeLink::Node(child);
        }
        if let Some(parent_rec) = self.storage.nodes.get_mut(parent_idx) {
            if parent_rec.first_child == NodeLink::None {
                parent_rec.first_child = NodeLink::Node(child);
            }
            parent_rec.last_child = NodeLink::Node(child);
        }
        child
    }

    /// Append a leaf child node without returning its handle.
    pub(super) fn append_leaf(&mut self, parent: MdNode, record: MdNodeRecord) {
        let node = self.push_child(parent, record);
        debug_assert!(
            schemas::u32_to_usize(node.0) < self.storage.nodes.len(),
            "appended leaf handle must be in bounds"
        );
    }

    /// Push a container frame onto `open_stack`.
    pub(super) fn push_frame(&mut self, node: MdNode, kind: Node) {
        self.storage.open_stack.push(OpenFrame {
            node,
            kind,
            plain_text: PlainTextBuffer(String::new()),
        });
    }

    /// Current top open container node on `open_stack`.
    pub(super) fn current_parent(&self) -> MdNode {
        self.storage
            .open_stack
            .last()
            .map_or(MdNode(0_u32), |frame| frame.node)
    }

    /// Append plain text into all enclosing frames that accumulate text (`Heading`, `Link`, `Image`).
    pub(super) fn accumulate_plain_text(&mut self, piece: MdSlice<'_>) {
        for frame in self.storage.open_stack.iter_mut().rev() {
            if matches!(frame.kind, Node::Heading | Node::Link | Node::Image) {
                frame.plain_text.0.push_str(piece.0);
            }
        }
    }
}
