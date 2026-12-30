//! Instrumented `CountingSyntaxTree` provider, plan builders, and PRNG for bounded-work tests.

#![cfg(test)]

use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectHit, DirectProgram, FileContext};
use super::super::harness::fixtures::{self as harness, DirectTestError, FixtureNode};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask;
use ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenSelection, TokenSignificance,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use std::cell::Cell;
use std::io::Write as _;

/// Immutable snapshot of exact `SyntaxTreeServicePort` call counts for one execution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct TreeOpCounts {
    /// Number of `open_tree` parse sessions opened.
    pub(super) parses: usize,
    /// Number of `node()` calls.
    pub(super) node_calls: usize,
    /// Number of `node_kind()` calls.
    pub(super) node_kind_calls: usize,
    /// Number of `children()` calls.
    pub(super) children_calls: usize,
    /// Number of `field_child()` calls.
    pub(super) field_child_calls: usize,
    /// Number of `field_children()` calls.
    pub(super) field_children_calls: usize,
    /// Number of `fact()` calls.
    pub(super) fact_calls: usize,
    /// Number of `with_fact_bytes()` calls.
    pub(super) with_fact_bytes_calls: usize,
    /// Bytes exposed to inspection, including repeated decoding of the same value.
    pub(super) fact_bytes: usize,
    /// Number of `tokens()` calls.
    pub(super) tokens_calls: usize,
    /// Tokens returned by all provider calls after applying the selection.
    pub(super) tokens_returned: usize,
}

impl TreeOpCounts {
    /// Sum of all eight instrumented `SyntaxTreeServicePort` operations.
    pub(super) const fn total_tree_ops(&self) -> usize {
        self.node_calls
            + self.node_kind_calls
            + self.children_calls
            + self.field_child_calls
            + self.field_children_calls
            + self.fact_calls
            + self.with_fact_bytes_calls
            + self.tokens_calls
    }

    /// Total fact lookups across both `fact()` and zero-copy `with_fact_bytes()`.
    pub(super) const fn total_fact_ops(&self) -> usize {
        self.fact_calls + self.with_fact_bytes_calls
    }

    /// Combined `field_children + node_kind + fact + with_fact_bytes` metric for Parent+Field checks.
    pub(super) const fn parent_field_work(&self) -> usize {
        self.field_children_calls
            + self.node_kind_calls
            + self.fact_calls
            + self.with_fact_bytes_calls
    }
}

/// Interior-mutable call counters attached to a `CountingProvider`.
pub(super) struct CountingCounters {
    parses: Cell<usize>,
    node_calls: Cell<usize>,
    node_kind_calls: Cell<usize>,
    children_calls: Cell<usize>,
    field_child_calls: Cell<usize>,
    field_children_calls: Cell<usize>,
    fact_calls: Cell<usize>,
    with_fact_bytes_calls: Cell<usize>,
    fact_bytes: Cell<usize>,
    tokens_calls: Cell<usize>,
    /// Number of selected direct lexical tokens.
    tokens_returned: Cell<usize>,
}

impl CountingCounters {
    /// Create zero-initialized call counters.
    pub(super) const fn empty() -> Self {
        Self {
            parses: Cell::new(0_usize),
            node_calls: Cell::new(0_usize),
            node_kind_calls: Cell::new(0_usize),
            children_calls: Cell::new(0_usize),
            field_child_calls: Cell::new(0_usize),
            field_children_calls: Cell::new(0_usize),
            fact_calls: Cell::new(0_usize),
            with_fact_bytes_calls: Cell::new(0_usize),
            fact_bytes: Cell::new(0_usize),
            tokens_calls: Cell::new(0_usize),
            tokens_returned: Cell::new(0_usize),
        }
    }

    /// Capture an immutable snapshot of all counters.
    pub(super) fn snapshot(&self) -> TreeOpCounts {
        TreeOpCounts {
            parses: self.parses.get(),
            node_calls: self.node_calls.get(),
            node_kind_calls: self.node_kind_calls.get(),
            children_calls: self.children_calls.get(),
            field_child_calls: self.field_child_calls.get(),
            field_children_calls: self.field_children_calls.get(),
            fact_calls: self.fact_calls.get(),
            with_fact_bytes_calls: self.with_fact_bytes_calls.get(),
            fact_bytes: self.fact_bytes.get(),
            tokens_calls: self.tokens_calls.get(),
            tokens_returned: self.tokens_returned.get(),
        }
    }

    /// Reset all counters to zero before a fresh execution.
    pub(super) fn reset(&self) {
        self.parses.set(0_usize);
        self.node_calls.set(0_usize);
        self.node_kind_calls.set(0_usize);
        self.children_calls.set(0_usize);
        self.field_child_calls.set(0_usize);
        self.field_children_calls.set(0_usize);
        self.fact_calls.set(0_usize);
        self.with_fact_bytes_calls.set(0_usize);
        self.fact_bytes.set(0);
        self.tokens_calls.set(0_usize);
        self.tokens_returned.set(0_usize);
    }
}

/// Synthetic `SyntaxTreeProviderServicePort` that counts every tree operation precisely.
pub(super) struct CountingProvider {
    /// Flat node arena rooted at index `0`.
    pub(super) nodes: Vec<FixtureNode>,
    /// Optional direct lexical tokens owned by node index.
    pub(super) tokens: Vec<(usize, SyntaxToken)>,
    /// Exact call counters.
    pub(super) counters: CountingCounters,
}

impl CountingProvider {
    /// Construct a new counting provider over `nodes` with no lexical tokens.
    pub(super) fn new(nodes: Vec<FixtureNode>) -> Self {
        Self {
            nodes,
            tokens: Vec::new(),
            counters: CountingCounters::empty(),
        }
    }
}

/// Realistic preorder walk using `node_kind` for `interest` and `enter_ancestor` for `AncestorsOnly`.
pub(super) struct CountingPreorderWalk<'a, T, V>(&'a T, &'a mut V);

impl<'a, T, V> From<(&'a T, &'a mut V)> for CountingPreorderWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<T, V> PreorderWalkServicePort for CountingPreorderWalk<'_, T, V>
where
    T: SyntaxTreeServicePort,
    V: PreorderVisitorServicePort<T::Node>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(self.0.root(), false)];
        let mut kids = NodeList(Vec::new());
        while let Some((node_idx, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node_idx);
                continue;
            }
            let kind = self.0.node_kind(node_idx);
            let leaf = self.0.is_leaf(node_idx);
            let descend = match self.1.interest(kind) {
                NodeInterest::SkipSubtree => false,
                NodeInterest::DescendOnly => leaf == Flag::Lowered,
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => false,
                NodeInterest::AncestorsOnly => {
                    let ok = self.1.enter_ancestor(node_idx, kind)? != WalkDecision::SkipSubtree;
                    if ok {
                        stack.push((node_idx, true));
                    }
                    ok
                }
                NodeInterest::Visit if leaf == Flag::Raised => {
                    let facts = self.0.node(node_idx);
                    self.1.visit_leaf(node_idx, facts)?;
                    false
                }
                NodeInterest::Visit => {
                    let facts = self.0.node(node_idx);
                    let ok = self.1.enter(node_idx, facts)? != WalkDecision::SkipSubtree;
                    if ok && leaf == Flag::Lowered {
                        stack.push((node_idx, true));
                    }
                    ok && leaf == Flag::Lowered
                }
            };
            if descend {
                kids.0.clear();
                self.0.children(node_idx, &mut kids);
                for &child in kids.0.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

/// Opaque node handle for `CountingSyntaxTree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct CountingNodeId(pub(super) usize);

/// Opaque storage token for `CountingProvider`.
#[derive(Default)]
pub(super) struct CountingStorage;

/// Instrumented read-only view implementing `SyntaxTreeServicePort`.
pub(super) struct CountingSyntaxTree<'a>(&'a CountingProvider);

impl SyntaxTreeServicePort for CountingSyntaxTree<'_> {
    type Node = CountingNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CountingPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        CountingNodeId(0_usize)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0
            .counters
            .node_calls
            .set(self.0.counters.node_calls.get() + 1_usize);
        self.0.nodes[node.0].facts
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.0
            .counters
            .node_kind_calls
            .set(self.0.counters.node_kind_calls.get() + 1_usize);
        self.0.nodes[node.0].facts.kind
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        self.0
            .counters
            .with_fact_bytes_calls
            .set(self.0.counters.with_fact_bytes_calls.get() + 1_usize);
        if matches!(
            property,
            SyntaxProperty::StaticName | SyntaxProperty::QualifiedName
        ) && let Some(name) = self.0.nodes[node.0].fact_name.as_deref()
        {
            let bytes = &self.0.counters.fact_bytes;
            bytes.set(bytes.get() + name.len());
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(name.as_bytes())));
        }
        Ok(SyntaxFactBytes::Absent)
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node.0].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        self.0
            .counters
            .children_calls
            .set(self.0.counters.children_calls.get() + 1_usize);
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(CountingNodeId),
        );
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        self.0
            .counters
            .field_child_calls
            .set(self.0.counters.field_child_calls.get() + 1_usize);
        let mut found = FieldChild::Absent;
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                found = match found {
                    FieldChild::Absent => FieldChild::Single(CountingNodeId(child)),
                    FieldChild::Single(_) | FieldChild::Multiple => return FieldChild::Multiple,
                };
            }
        }
        found
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        self.0
            .counters
            .field_children_calls
            .set(self.0.counters.field_children_calls.get() + 1_usize);
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(CountingNodeId(child));
            }
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.0
            .counters
            .tokens_calls
            .set(self.0.counters.tokens_calls.get() + 1_usize);
        for &(owner, tok) in &self.0.tokens {
            if owner != node.0 {
                continue;
            }
            let keep = match selection {
                TokenSelection::All => true,
                TokenSelection::SignificantOnly => {
                    tok.significance == TokenSignificance::Significant
                }
                TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
            };
            if keep {
                self.0
                    .counters
                    .tokens_returned
                    .set(self.0.counters.tokens_returned.get() + 1);
                out.0.push(tok);
            }
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0
            .counters
            .fact_calls
            .set(self.0.counters.fact_calls.get() + 1_usize);
        if matches!(
            property,
            SyntaxProperty::StaticName | SyntaxProperty::QualifiedName
        ) {
            return Ok(self.0.nodes[node.0]
                .fact_name
                .as_deref()
                .map_or(SyntaxValue::Absent, |name| SyntaxValue::Text(name.into())));
        }
        if property == SyntaxProperty::NumericValue {
            return Ok(self.0.nodes[node.0]
                .fact_number
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into())));
        }
        Ok(SyntaxValue::Absent)
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|&(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        TokenCollectorServicePort::collect_file_tokens(
            &token_collector_factory::new(Off, self),
            selection,
            out,
        );
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

/// Session bridge opening a `CountingSyntaxTree` for `DirectMatchService`.
pub(super) struct CountingSession<'a, C>(&'a CountingProvider, &'a mut C);

impl<'a, C>
    From<(
        &'a CountingProvider,
        TreeSessionContext<'a, C, CountingStorage>,
    )> for CountingSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (
            &'a CountingProvider,
            TreeSessionContext<'a, C, CountingStorage>,
        ),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for CountingSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0
            .counters
            .parses
            .set(self.0.counters.parses.get() + 1_usize);
        let tree = CountingSyntaxTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for CountingProvider {
    type Storage = CountingStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CountingSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        CountingStorage
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-counting-provider"))
    }

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }
}

/// Execute `program` against `provider`, returning sorted hits and exact tree-op counts.
pub(super) fn execute_counted(
    program: &DirectProgram,
    provider: &CountingProvider,
    file: &str,
    source: &[u8],
) -> Result<(Vec<DirectHit>, TreeOpCounts), DirectTestError> {
    provider.counters.reset();
    let mut exec = harness::make_exec(provider);
    let hits = exec
        .execute(program, FileContext::from(file), ByteSlice::from(source))?
        .hits;
    Ok((hits, provider.counters.snapshot()))
}

/// Compute `large / small` as `f64` without `as` casts.
pub(super) fn ratio_f64(large: usize, small: usize) -> f64 {
    let num = f64::from(u32::try_from(large).unwrap_or(u32::MAX));
    let den = f64::from(u32::try_from(small.max(1_usize)).unwrap_or(u32::MAX));
    num / den
}

/// Write one diagnostic report line to stderr (visible under `--nocapture`).
pub(super) fn report_line(line: &str) {
    if let Err(err) = writeln!(std::io::stderr(), "{line}") {
        panic!("stderr write failed: {err}");
    }
}

/// Build a `StructuralMatch` for a single AST node kind.
pub(super) fn match_node(
    kind: u16,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(kind)],
        tests,
        edges,
        capture,
    }
}

/// Build a direct unkeyed `StructuralEdge`.
pub(super) fn edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

/// Build a direct keyed `StructuralEdge`.
pub(super) fn keyed_edge(
    navigation: Navigation,
    seal: Seal,
    key: EdgeKey,
    target: StructuralMatch,
) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key,
        target,
    }
}

/// Build a single-clause `MatchPlan`.
pub(super) fn plan(root: StructuralMatch, conditions: Vec<MatchCondition>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            extent: MatchExtent::Single,
            conditions,
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// Append `token` followed by a space to `src`, returning its `(start, end)` byte offsets.
pub(super) fn push_bytes(src: &mut Vec<u8>, token: &[u8]) -> (u32, u32) {
    let start = u32::try_from(src.len()).unwrap_or(0_u32);
    src.extend_from_slice(token);
    let end = u32::try_from(src.len()).unwrap_or(start);
    src.push(b' ');
    (start, end)
}

/// Zero-dependency deterministic `SplitMix64` PRNG for seeded tree generation.
pub(super) struct SplitMix64(u64);

impl SplitMix64 {
    /// Seed a new deterministic generator.
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15_u64))
    }

    /// Produce the next pseudo-random `u64`.
    pub(super) const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15_u64);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30_u32)).wrapping_mul(0xBF58_476D_1CE4_E5B9_u64);
        mixed = (mixed ^ (mixed >> 27_u32)).wrapping_mul(0x94D0_49BB_1331_11EB_u64);
        mixed ^ (mixed >> 31_u32)
    }

    /// Produce a deterministic index in `0..bound`.
    pub(super) fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1_usize {
            return 0_usize;
        }
        let modulus = u64::try_from(bound).unwrap_or(1_u64);
        usize::try_from(self.next_u64() % modulus).unwrap_or(0_usize)
    }
}

/// Indexed equality over the static names of prior siblings.
pub(super) fn keyed_sibling_plan() -> MatchPlan {
    plan(
        match_node(
            2_u16,
            Vec::new(),
            vec![keyed_edge(
                Navigation::After,
                Seal::Exists,
                EdgeKey::Equal {
                    sibling: Count(1_usize),
                    owner: Count(0_usize),
                    property: MatchProperty::Fact(SyntaxProperty::StaticName),
                },
                match_node(
                    2_u16,
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Operand(Count(1_usize)),
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    )
}

/// Build container `kind=1` with `count` siblings (`kind=2`): half duplicate pairs, half unique.
pub(super) fn build_keyed_sibling_tree(count: usize) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(count * 10_usize);
    let mut nodes = vec![
        harness::make_node(0_u16, 0_u16, 0_u32, 0_u32, vec![1_usize]),
        harness::make_node(1_u16, 0_u16, 0_u32, 0_u32, Vec::with_capacity(count)),
    ];
    let mut children = Vec::with_capacity(count);
    let half = count / 2_usize;
    for idx in 0_usize..count {
        let name = if idx < half {
            format!("dup_{:03}", idx / 2_usize)
        } else {
            format!("uniq_{idx:03}")
        };
        let (start, end) = push_bytes(&mut src, name.as_bytes());
        children.push(nodes.len());
        nodes.push(harness::make_leaf_node(2_u16, 0_u16, start, end, &name));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].children = children;
    (CountingProvider::new(nodes), src)
}
