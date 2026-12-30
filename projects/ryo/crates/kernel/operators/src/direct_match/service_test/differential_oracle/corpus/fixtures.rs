//! Deterministic adversarial synthetic tree corpus for fast in-process differential testing.

#![cfg(test)]

use super::super::super::harness::fixtures::{self as harness, FixtureNode, FixtureProvider};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{FieldCode, GrammarClosure, KindBits, Offset, SyntaxAcceptance};
use std::cell::Cell;

/// Root container kind (`0`), nested block (`1`), wrapper (`2`), call (`3`), binary (`4`),
/// identifier (`5`), literal (`6`), and lexical token kinds (`50`, `51`, `52`).
pub(in super::super) const K_ROOT: u16 = 0;
pub(in super::super) const K_BLOCK: u16 = 1;
pub(in super::super) const K_WRAP: u16 = 2;
pub(in super::super) const K_CALL: u16 = 3;
pub(in super::super) const K_BIN: u16 = 4;
pub(in super::super) const K_IDENT: u16 = 5;
pub(in super::super) const K_LIT: u16 = 6;
pub(in super::super) const K_TOK_OP: u16 = 50;
pub(in super::super) const K_TOK_PUNCT: u16 = 51;
pub(in super::super) const K_TOK_TRIVIA: u16 = 52;
pub(in super::super) const K_OP_TAG_A: u16 = 90;
pub(in super::super) const K_OP_TAG_B: u16 = 91;

/// One synthetic tree + source buffer test case in a differential corpus.
pub(in super::super::super) struct SyntheticCase {
    /// Human-readable deterministic case identifier for mismatch diagnostics.
    pub(in super::super) name: String,
    /// Synthetic AST + token fixture provider.
    pub(in super::super) provider: FixtureProvider,
    /// Backing UTF-8 source bytes aligned with every node and token span.
    pub(in super::super) source: Vec<u8>,
}

/// Deterministic `SplitMix64` PRNG for repeatable adversarial tree generation.
struct SplitMix64(u64);

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e37_79b9_7f4a_7c15))
    }

    const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        let Ok(bound_u64) = u64::try_from(bound) else {
            return 0;
        };
        usize::try_from(self.next_u64() % bound_u64).unwrap_or(0)
    }
}

/// Compact specification for constructing one synthetic fixture node.
struct NodeSpec<'a> {
    kind: u16,
    field: u16,
    tag: OperatorTag,
    span_bounds: (u32, u32),
    children: Vec<usize>,
    name: &'a str,
    number: i64,
}

fn push_bytes(src: &mut Vec<u8>, bytes: &[u8]) -> (u32, u32) {
    let start = u32::try_from(src.len()).unwrap_or(0);
    src.extend_from_slice(bytes);
    let end = u32::try_from(src.len()).unwrap_or(start);
    src.push(b' ');
    (start, end)
}

fn make_tagged_node(spec: NodeSpec<'_>) -> FixtureNode {
    FixtureNode {
        facts: NodeFacts {
            kind: KindBits(spec.kind),
            field: FieldCode(spec.field),
            tag: spec.tag,
            span: harness::span(spec.span_bounds.0, spec.span_bounds.1),
        },
        children: spec.children,
        fact_name: if spec.name.is_empty() {
            None
        } else {
            Some(spec.name.to_owned())
        },
        fact_number: Some(spec.number),
    }
}

fn provider_from_parts(
    nodes: Vec<FixtureNode>,
    tokens: Vec<(usize, SyntaxToken)>,
) -> FixtureProvider {
    FixtureProvider {
        nodes,
        tokens,
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

/// Complete sound `GrammarClosure` covering every AST kind generated in the synthetic corpus.
pub(in super::super) fn synthetic_grammar() -> Vec<GrammarClosure> {
    let all_non_root = vec![K_BLOCK, K_WRAP, K_CALL, K_BIN, K_IDENT, K_LIT];
    vec![
        GrammarClosure {
            root: K_ROOT,
            children: all_non_root.clone(),
            descendants: all_non_root.clone(),
        },
        GrammarClosure {
            root: K_BLOCK,
            children: all_non_root.clone(),
            descendants: all_non_root.clone(),
        },
        GrammarClosure {
            root: K_WRAP,
            children: all_non_root.clone(),
            descendants: all_non_root.clone(),
        },
        GrammarClosure {
            root: K_CALL,
            children: all_non_root.clone(),
            descendants: all_non_root.clone(),
        },
        GrammarClosure {
            root: K_BIN,
            children: all_non_root.clone(),
            descendants: all_non_root,
        },
        GrammarClosure {
            root: K_IDENT,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: K_LIT,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ]
}

/// Deeply nested alternating `K_BLOCK`/`K_WRAP`/`K_CALL` chain testing `Ancestor`/`Nearest`/`AncestorCount`.
fn build_deep_nesting_case(depth: usize) -> SyntheticCase {
    let mut src = Vec::with_capacity(depth * 24);
    let mut nodes = vec![harness::make_node(K_ROOT, 0, 0, 0, vec![1])];
    let mut tokens = Vec::new();
    let names = ["alpha_fn", "beta_fn", "gamma_fn", "delta_fn"];
    for level in 0..depth {
        let cur = nodes.len();
        let container_kind = [K_BLOCK, K_CALL, K_WRAP][level % 3];
        let fname = names[level % names.len()];
        let arg_name = if level.is_multiple_of(2) {
            "arg_even"
        } else {
            "arg_odd"
        };
        let callee_span = push_bytes(&mut src, fname.as_bytes());
        let arg_span = push_bytes(&mut src, arg_name.as_bytes());
        let tok_span = push_bytes(&mut src, b"+");
        let mut kids = vec![cur + 1, cur + 2];
        if level + 1 < depth {
            kids.push(cur + 3);
        }
        let tag = OperatorTag::Kind(KindBits(if level.is_multiple_of(2) {
            K_OP_TAG_A
        } else {
            K_OP_TAG_B
        }));
        let num = i64::try_from(level % 5).unwrap_or(0);
        nodes.push(make_tagged_node(NodeSpec {
            kind: container_kind,
            field: if level == 0 { 0 } else { 2 },
            tag,
            span_bounds: (callee_span.0, tok_span.1),
            children: kids,
            name: fname,
            number: num,
        }));
        nodes.push(make_tagged_node(NodeSpec {
            kind: K_IDENT,
            field: 1,
            tag: OperatorTag::Absent,
            span_bounds: callee_span,
            children: Vec::new(),
            name: fname,
            number: num,
        }));
        nodes.push(make_tagged_node(NodeSpec {
            kind: K_LIT,
            field: 2,
            tag: OperatorTag::Absent,
            span_bounds: arg_span,
            children: Vec::new(),
            name: arg_name,
            number: num,
        }));
        tokens.push((
            cur,
            SyntaxToken {
                kind: KindBits(K_TOK_OP),
                field: FieldCode(1),
                span: harness::span(tok_span.0, tok_span.1),
                significance: TokenSignificance::Significant,
            },
        ));
    }
    let total = u32::try_from(src.len()).unwrap_or(0);
    nodes[0].facts.span.end = Offset(total);
    SyntheticCase {
        name: format!("deep_nesting_{depth}"),
        provider: provider_from_parts(nodes, tokens),
        source: src,
    }
}

/// Wide sibling fanout under one parent with repeated/colliding names, numbers, and mixed tokens.
fn build_wide_siblings_case(width: usize) -> SyntheticCase {
    let mut src = Vec::with_capacity(width * 20);
    let mut nodes = vec![
        harness::make_node(K_ROOT, 0, 0, 0, vec![1]),
        harness::make_node(K_BLOCK, 0, 0, 0, Vec::new()),
    ];
    let mut tokens = Vec::new();
    let names = ["alpha_fn", "beta_fn", "gamma_fn", "delta_fn", "shared_key"];
    let mut block_kids = Vec::with_capacity(width);
    for idx in 0..width {
        let name = names[idx % names.len()];
        let sp = push_bytes(&mut src, name.as_bytes());
        let kind = [K_IDENT, K_LIT, K_CALL, K_BIN][idx % 4];
        let field = u16::try_from((idx % 3) + 1).unwrap_or(1);
        let num = i64::try_from(idx % 4).unwrap_or(0);
        let tag = if idx.is_multiple_of(2) {
            OperatorTag::Kind(KindBits(K_OP_TAG_A))
        } else {
            OperatorTag::Absent
        };
        let node_idx = nodes.len();
        block_kids.push(node_idx);
        if kind == K_CALL || kind == K_BIN {
            let child_sp = push_bytes(&mut src, name.as_bytes());
            nodes.push(make_tagged_node(NodeSpec {
                kind,
                field,
                tag,
                span_bounds: (sp.0, child_sp.1),
                children: vec![node_idx + 1],
                name,
                number: num,
            }));
            nodes.push(make_tagged_node(NodeSpec {
                kind: K_IDENT,
                field: 1,
                tag: OperatorTag::Absent,
                span_bounds: child_sp,
                children: Vec::new(),
                name,
                number: num,
            }));
        } else {
            nodes.push(make_tagged_node(NodeSpec {
                kind,
                field,
                tag,
                span_bounds: sp,
                children: Vec::new(),
                name,
                number: num,
            }));
        }
        push_wide_sibling_tokens(idx, &mut src, &mut tokens);
    }
    let total = u32::try_from(src.len()).unwrap_or(0);
    nodes[0].facts.span.end = Offset(total);
    nodes[1].facts.span.end = Offset(total);
    nodes[1].children = block_kids;
    SyntheticCase {
        name: format!("wide_siblings_{width}"),
        provider: provider_from_parts(nodes, tokens),
        source: src,
    }
}

fn push_wide_sibling_tokens(idx: usize, src: &mut Vec<u8>, tokens: &mut Vec<(usize, SyntaxToken)>) {
    let tok_sp = push_bytes(src, if idx.is_multiple_of(3) { b"," } else { b"+" });
    tokens.push((
        1,
        SyntaxToken {
            kind: KindBits(if idx.is_multiple_of(3) {
                K_TOK_PUNCT
            } else {
                K_TOK_OP
            }),
            field: if idx.is_multiple_of(2) {
                FieldCode(1)
            } else {
                FieldCode::NO_FIELD
            },
            span: harness::span(tok_sp.0, tok_sp.1),
            significance: TokenSignificance::Significant,
        },
    ));
    if idx.is_multiple_of(5) {
        let trivia_sp = push_bytes(src, b"/*t*/");
        tokens.push((
            1,
            SyntaxToken {
                kind: KindBits(K_TOK_TRIVIA),
                field: FieldCode::NO_FIELD,
                span: harness::span(trivia_sp.0, trivia_sp.1),
                significance: TokenSignificance::Trivia,
            },
        ));
    }
}

fn overlapping_tokens(s0: (u32, u32), s1: (u32, u32)) -> Vec<(usize, SyntaxToken)> {
    vec![
        (
            2,
            SyntaxToken {
                kind: KindBits(K_TOK_OP),
                field: FieldCode(1),
                span: harness::span(s0.0, s0.1),
                significance: TokenSignificance::Significant,
            },
        ),
        (
            2,
            SyntaxToken {
                kind: KindBits(K_TOK_TRIVIA),
                field: FieldCode::NO_FIELD,
                span: harness::span(s0.0, s0.1),
                significance: TokenSignificance::Trivia,
            },
        ),
        (
            2,
            SyntaxToken {
                kind: KindBits(K_TOK_PUNCT),
                field: FieldCode(2),
                span: harness::span(s1.0, s1.1),
                significance: TokenSignificance::Significant,
            },
        ),
        (
            5,
            SyntaxToken {
                kind: KindBits(K_TOK_OP),
                field: FieldCode(1),
                span: harness::span(s1.0, s1.1),
                significance: TokenSignificance::Significant,
            },
        ),
    ]
}

/// Adversarial overlapping and identical spans across nested wrappers, sibling nodes, and tokens.
fn build_overlapping_identical_spans_case() -> SyntheticCase {
    let mut src = Vec::new();
    let s0 = push_bytes(&mut src, b"alpha_fn");
    let s1 = push_bytes(&mut src, b"beta_fn");
    let s2 = push_bytes(&mut src, b"shared_key");
    let total = u32::try_from(src.len()).unwrap_or(0);
    let leaf = |kind: u16, field: u16, bounds: (u32, u32), name: &'static str, number: i64| {
        make_tagged_node(NodeSpec {
            kind,
            field,
            tag: OperatorTag::Absent,
            span_bounds: bounds,
            children: Vec::new(),
            name,
            number,
        })
    };
    let nodes = vec![
        harness::make_node(K_ROOT, 0, 0, total, vec![1, 5]),
        make_tagged_node(NodeSpec {
            kind: K_BLOCK,
            field: 0,
            tag: OperatorTag::Kind(KindBits(K_OP_TAG_A)),
            span_bounds: (s0.0, s2.1),
            children: vec![2],
            name: "alpha_fn",
            number: 1,
        }),
        make_tagged_node(NodeSpec {
            kind: K_WRAP,
            field: 1,
            tag: OperatorTag::Absent,
            span_bounds: (s0.0, s2.1),
            children: vec![3, 4, 9],
            name: "alpha_fn",
            number: 1,
        }),
        make_tagged_node(NodeSpec {
            kind: K_CALL,
            field: 1,
            tag: OperatorTag::Kind(KindBits(K_OP_TAG_A)),
            span_bounds: s0,
            children: vec![6, 7],
            name: "alpha_fn",
            number: 2,
        }),
        make_tagged_node(NodeSpec {
            kind: K_CALL,
            field: 1,
            tag: OperatorTag::Kind(KindBits(K_OP_TAG_B)),
            span_bounds: s0,
            children: vec![8],
            name: "alpha_fn",
            number: 2,
        }),
        make_tagged_node(NodeSpec {
            kind: K_BIN,
            field: 2,
            tag: OperatorTag::Kind(KindBits(K_OP_TAG_A)),
            span_bounds: (s1.0, s2.1),
            children: vec![10, 11],
            name: "beta_fn",
            number: 3,
        }),
        leaf(K_IDENT, 1, s0, "alpha_fn", 2),
        leaf(K_LIT, 2, s0, "alpha_fn", 2),
        leaf(K_IDENT, 1, s0, "alpha_fn", 2),
        leaf(K_IDENT, 2, s1, "beta_fn", 2),
        leaf(K_IDENT, 1, s1, "beta_fn", 3),
        leaf(K_IDENT, 2, s2, "shared_key", 3),
    ];
    SyntheticCase {
        name: String::from("overlapping_identical_spans"),
        provider: provider_from_parts(nodes, overlapping_tokens(s0, s1)),
        source: src,
    }
}

/// Stateful generator for one randomized adversarial tree combining all corner cases.
struct RandomTreeBuilder {
    rng: SplitMix64,
    src: Vec<u8>,
    nodes: Vec<FixtureNode>,
    tokens: Vec<(usize, SyntaxToken)>,
    containers: Vec<usize>,
    last_span: (u32, u32),
}

impl RandomTreeBuilder {
    fn new(seed: u64, cap: usize) -> Self {
        Self {
            rng: SplitMix64::new(seed),
            src: Vec::with_capacity(cap * 12),
            nodes: vec![harness::make_node(K_ROOT, 0, 0, 0, Vec::new())],
            tokens: Vec::new(),
            containers: vec![0],
            last_span: (0, 0),
        }
    }

    fn append_random_child(&mut self, parent_idx: usize) {
        let names = [
            "alpha_fn",
            "beta_fn",
            "gamma_fn",
            "delta_fn",
            "shared_key",
            "rare_needle_xyz",
        ];
        let is_container = self.rng.next_usize(3) == 0;
        let kind = if is_container {
            [K_BLOCK, K_WRAP, K_CALL, K_BIN][self.rng.next_usize(4)]
        } else {
            [K_IDENT, K_LIT][self.rng.next_usize(2)]
        };
        let field = u16::try_from(self.rng.next_usize(4)).unwrap_or(0);
        let name = names[self.rng.next_usize(names.len())];
        let bounds = if self.last_span.1 > self.last_span.0 && self.rng.next_usize(6) == 0 {
            self.last_span
        } else {
            let sp = push_bytes(&mut self.src, name.as_bytes());
            self.last_span = sp;
            sp
        };
        let tag = match self.rng.next_usize(3) {
            0 => OperatorTag::Kind(KindBits(K_OP_TAG_A)),
            1 => OperatorTag::Kind(KindBits(K_OP_TAG_B)),
            _ => OperatorTag::Absent,
        };
        let num = i64::try_from(self.rng.next_usize(6)).unwrap_or(0);
        let new_idx = self.nodes.len();
        self.nodes.push(make_tagged_node(NodeSpec {
            kind,
            field,
            tag,
            span_bounds: bounds,
            children: Vec::new(),
            name,
            number: num,
        }));
        self.nodes[parent_idx].children.push(new_idx);
        if is_container {
            self.containers.push(new_idx);
        }
        if self.rng.next_usize(3) == 0 {
            self.append_random_token(parent_idx, bounds);
        }
    }

    fn append_random_token(&mut self, parent_idx: usize, fallback_bounds: (u32, u32)) {
        let tok_kind = [K_TOK_OP, K_TOK_PUNCT, K_TOK_TRIVIA][self.rng.next_usize(3)];
        let tok_bounds = if self.rng.next_usize(4) == 0 {
            fallback_bounds
        } else {
            push_bytes(
                &mut self.src,
                match tok_kind {
                    K_TOK_OP => b"+",
                    K_TOK_PUNCT => b";",
                    _ => b"/*c*/",
                },
            )
        };
        self.tokens.push((
            parent_idx,
            SyntaxToken {
                kind: KindBits(tok_kind),
                field: if tok_kind == K_TOK_TRIVIA {
                    FieldCode::NO_FIELD
                } else {
                    FieldCode(u16::try_from(self.rng.next_usize(3)).unwrap_or(0))
                },
                span: harness::span(tok_bounds.0, tok_bounds.1),
                significance: if tok_kind == K_TOK_TRIVIA {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                },
            },
        ));
    }

    fn finish(mut self, seed: u64) -> SyntheticCase {
        let total = u32::try_from(self.src.len()).unwrap_or(0);
        self.nodes[0].facts.span.end = Offset(total);
        for idx in (1..self.nodes.len()).rev() {
            let mut lo = self.nodes[idx].facts.span.start.0;
            let mut hi = self.nodes[idx].facts.span.end.0;
            for &child in &self.nodes[idx].children {
                lo = lo.min(self.nodes[child].facts.span.start.0);
                hi = hi.max(self.nodes[child].facts.span.end.0);
            }
            self.nodes[idx].facts.span.start = Offset(lo);
            self.nodes[idx].facts.span.end = Offset(hi);
        }
        SyntheticCase {
            name: format!("random_seed_{seed}"),
            provider: provider_from_parts(self.nodes, self.tokens),
            source: self.src,
        }
    }
}

fn build_random_adversarial_case(seed: u64) -> SyntheticCase {
    let mut seed_rng = SplitMix64::new(seed);
    let target_nodes = 40 + seed_rng.next_usize(65);
    let mut builder = RandomTreeBuilder::new(seed, target_nodes);
    while builder.nodes.len() < target_nodes {
        let parent_pos = builder.rng.next_usize(builder.containers.len());
        let parent_idx = builder.containers[parent_pos];
        let remaining = target_nodes - builder.nodes.len();
        let fanout = (1 + builder.rng.next_usize(9)).min(remaining);
        for _ in 0..fanout {
            builder.append_random_child(parent_idx);
        }
    }
    builder.finish(seed)
}

/// Builds the full deterministic adversarial synthetic corpus (`29` trees, runs in `< 1s`).
pub(in super::super) fn build_adversarial_corpus() -> Vec<SyntheticCase> {
    let mut corpus = Vec::with_capacity(29);
    corpus.push(build_deep_nesting_case(36));
    corpus.push(build_wide_siblings_case(32));
    corpus.push(build_overlapping_identical_spans_case());
    for seed in 1_u64..=26_u64 {
        corpus.push(build_random_adversarial_case(seed));
    }
    corpus
}
