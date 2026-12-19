//! Private traversals over the same OXC parser instance.
use super::types::{
    ArenaCapacity, CollectDecoded, FlatArena, IdentPlace, NodeIndex, OxcDecoded, ScratchHandles,
    TrackNodes, VisitDepth,
};
use crate::domain::file_view::types::{SemanticFacts, SiblingHandle, WalkBuffers};
use oxc_ast_visit::Visit;
use oxc_semantic::Scoping;
use ryo_language::FileColumns;
use ryo_language::NameText;
pub(super) mod arena;
pub(super) mod flow;
pub(super) mod patterns;
pub(super) mod projection;
pub(super) mod semantics;
pub(super) mod writer;

/// Parser passes share the admitted source reader and observer.
pub(super) struct SyntaxOxcPassReader<'a, I, T> {
    /// The observer for this file.
    pub(super) instruments: &'a I,
    /// Reads the valid UTF-8 source prefix.
    pub(super) source: &'a T,
}

/// Numbering additionally borrows the worker's roles and this file's tree output.
pub(super) struct SyntaxOxcWriterReader<'a, I, T, R, D, Tree> {
    /// Parser traversals selected for the admitted file.
    pub(super) instruments: &'a I,
    /// The selected reader of file text.
    pub(super) source: &'a T,
    /// Field policy for each child.
    pub(super) roles: &'a R,
    /// Literal decoder.
    pub(super) decoder: &'a D,
    /// Receives syntax and diagnostics.
    pub(super) builder: &'a mut Tree,
    /// Reused numbering buffers.
    pub(super) buffers: &'a mut WalkBuffers,
}

/// Dedicated Oxc AST visitor state while projecting an Oxc AST into `FlatArena`.
pub(super) struct ArenaState<'buf> {
    /// Source text being projected, used to skip redundant decoded entries for unescaped identifiers.
    pub(super) source: NameText<'buf>,
    /// Flat arena receiving projected nodes, properties, and decoded strings.
    pub(super) arena: &'buf mut FlatArena,
    /// Stack of open AST nodes currently being visited, reused from `WalkBuffers`.
    pub(super) open: &'buf mut Vec<SiblingHandle>,
    /// Completed root node index slot filled when the root closes.
    pub(super) root: &'buf mut Option<NodeIndex>,
    /// Parser-decoded values indexed by their exact source ranges.
    pub(super) decoded: &'buf mut Vec<OxcDecoded>,
    /// Native node whose typed callback finishes its projection after the upstream walk.
    pub(super) deferred: Option<VisitDepth>,
    /// Reusable buffer for sorting a node's child list during `attach`.
    pub(super) sort_scratch: &'buf mut Vec<SiblingHandle>,
    /// Whether to record semantic `NodeId` mappings for lazy CFG projection.
    pub(super) track_nodes: TrackNodes,
    /// Whether to collect decoded token values (`Yes` for syntax walk, `No` for CFG mapping).
    pub(super) collect_decoded: CollectDecoded,
}

/// Dedicated Oxc AST visitor state collecting lazy `ReferenceFact` and `RedeclarationFact` entries from `Scoping`.
pub(super) struct SemanticState<'s, 't, 'out> {
    /// Finalized file tree for shorthand disambiguation.
    pub(super) tree: &'t FileColumns,
    /// All `Node::Identifier` and `Node::JSXIdentifier` positions sorted stably by `span.start`.
    pub(super) sorted_idents: &'t [IdentPlace],
    /// Computed `oxc_semantic::Scoping`.
    pub(super) scoping: &'s Scoping,
    /// Output semantic facts container.
    pub(super) out: &'out mut SemanticFacts,
}

/// Selects the Oxc AST visitors bound to `SyntaxOxcPassReader`.
pub(super) trait VisitorSession {
    /// Borrowed visitor projecting an Oxc AST into `FlatArena`.
    type Arena<'buf>: for<'a> Visit<'a>
        + From<(
            NameText<'buf>,
            TrackNodes,
            CollectDecoded,
            ArenaCapacity,
            &'buf mut FlatArena,
            &'buf mut Vec<OxcDecoded>,
            &'buf mut Option<NodeIndex>,
            ScratchHandles<'buf>,
        )>;

    /// Borrowed visitor collecting `SemanticFacts` from an already-computed `Scoping`.
    type Semantic<'s, 't, 'out>: for<'a> Visit<'a>
        + From<(
            &'t FileColumns,
            &'t [IdentPlace],
            &'s Scoping,
            &'out mut SemanticFacts,
        )>;
}

impl<'a, I, T> From<(&'a I, &'a T)> for SyntaxOxcPassReader<'a, I, T> {
    fn from((instruments, source): (&'a I, &'a T)) -> Self {
        Self {
            instruments,
            source,
        }
    }
}

impl<'a, I, T, R, D, Tree>
    From<(
        &'a I,
        &'a T,
        &'a R,
        &'a D,
        &'a mut Tree,
        &'a mut WalkBuffers,
    )> for SyntaxOxcWriterReader<'a, I, T, R, D, Tree>
{
    fn from(
        (instruments, source, roles, decoder, builder, buffers): (
            &'a I,
            &'a T,
            &'a R,
            &'a D,
            &'a mut Tree,
            &'a mut WalkBuffers,
        ),
    ) -> Self {
        Self {
            instruments,
            source,
            roles,
            decoder,
            builder,
            buffers,
        }
    }
}

impl<'buf>
    From<(
        NameText<'buf>,
        TrackNodes,
        CollectDecoded,
        ArenaCapacity,
        &'buf mut FlatArena,
        &'buf mut Vec<OxcDecoded>,
        &'buf mut Option<NodeIndex>,
        ScratchHandles<'buf>,
    )> for ArenaState<'buf>
{
    fn from(
        (source, track_nodes, collect_decoded, capacity, arena, decoded, root, buffers): (
            NameText<'buf>,
            TrackNodes,
            CollectDecoded,
            ArenaCapacity,
            &'buf mut FlatArena,
            &'buf mut Vec<OxcDecoded>,
            &'buf mut Option<NodeIndex>,
            ScratchHandles<'buf>,
        ),
    ) -> Self {
        let node_cap = usize::from(capacity.nodes);
        let decoded_cap = usize::from(capacity.tokens) / 4_usize;
        let text_cap = usize::from(capacity.source_bytes) / 4_usize;
        arena.nodes.clear();
        if arena.nodes.capacity() < node_cap {
            arena.nodes.reserve(node_cap);
        }
        arena.leaves.clear();
        arena.properties.clear();
        if collect_decoded == CollectDecoded::Yes && arena.properties.capacity() < 4_usize {
            arena.properties.reserve(4_usize);
        }
        arena.text_pool.0.clear();
        if collect_decoded == CollectDecoded::Yes && arena.text_pool.0.capacity() < text_cap {
            arena.text_pool.0.reserve(text_cap);
        }
        arena.decoded_ranges.clear();
        if collect_decoded == CollectDecoded::Yes && arena.decoded_ranges.capacity() < decoded_cap {
            arena.decoded_ranges.reserve(decoded_cap);
        }
        arena.node_ids.clear();
        if track_nodes == TrackNodes::Yes && arena.node_ids.capacity() < node_cap {
            arena.node_ids.reserve(node_cap);
        }
        decoded.clear();
        if collect_decoded == CollectDecoded::Yes && decoded.capacity() < decoded_cap {
            decoded.reserve(decoded_cap);
        }
        *root = None;
        Self {
            source,
            arena,
            open: buffers.open,
            root,
            decoded,
            deferred: None,
            sort_scratch: buffers.sibling,
            track_nodes,
            collect_decoded,
        }
    }
}

impl<'s, 't, 'out>
    From<(
        &'t FileColumns,
        &'t [IdentPlace],
        &'s Scoping,
        &'out mut SemanticFacts,
    )> for SemanticState<'s, 't, 'out>
{
    fn from(
        (tree, sorted_idents, scoping, out): (
            &'t FileColumns,
            &'t [IdentPlace],
            &'s Scoping,
            &'out mut SemanticFacts,
        ),
    ) -> Self {
        Self {
            tree,
            sorted_idents,
            scoping,
            out,
        }
    }
}
