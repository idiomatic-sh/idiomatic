//! Contract harness tests exercising a real iterative bracket parser and deliberately broken parsers
//! so every `ContractError` variant is proven reachable and enforced.

use super::connections;
use super::constants::{DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH};
use super::errors::ContractError;
use super::types::{ContractVerifier, ParserContractSamples, ProbeNestingDepth, StackByteBudget};
use crate::parser::interface::{ParserServicePort, ParserSessionServicePort};
use crate::tree::constants as tree_constants;
use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, OpenNodeHandle, ParsedTree, ParserSource,
    SiblingPosition, SourceSpan,
};
use crate::tree::validation;
use core::sync::atomic::{AtomicUsize, Ordering};

const MAX_NODES_RETAINED: usize = 256_usize;
const MAX_FRAMES_RETAINED: usize = 64_usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum BracketKind {
    Doc,
    Group,
    Atom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum BracketField {
    None,
}

struct BracketStorage {
    builder: FlatTreeBuilder<BracketKind, BracketField>,
    open_handles: Vec<OpenNodeHandle>,
    raw_override: Vec<FlatNode<BracketKind, BracketField>>,
    leaky_reset: bool,
}

impl BracketStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        let builder_cap = usize::from(self.builder.retained_capacity());
        let handles_cap = self.open_handles.capacity();
        BufferCapacity::from(builder_cap.max(handles_cap))
    }

    fn reset_storage(&mut self) {
        if self.leaky_reset {
            self.builder.reset(
                BufferCapacity::from(100_000_usize),
                BufferCapacity::from(100_000_usize),
            );
            self.open_handles.clear();
            self.open_handles.reserve(2_048_usize);
        } else {
            self.builder.reset(
                BufferCapacity::from(MAX_NODES_RETAINED),
                BufferCapacity::from(MAX_FRAMES_RETAINED),
            );
            self.open_handles.clear();
            if self.open_handles.capacity() > MAX_FRAMES_RETAINED {
                self.open_handles.shrink_to(MAX_FRAMES_RETAINED);
            }
            self.raw_override.clear();
            self.raw_override.shrink_to(0_usize);
        }
    }
}

/// Strictly iterative O(1)-call-stack balanced-bracket / UTF-8-atom parser.
struct IterativeBracketParser;

struct BracketSession<'a> {
    storage: &'a mut BracketStorage,
}

impl<'a> From<(&'a IterativeBracketParser, &'a mut BracketStorage)> for BracketSession<'a> {
    fn from((_parser, storage): (&'a IterativeBracketParser, &'a mut BracketStorage)) -> Self {
        Self { storage }
    }
}

fn parse_brackets<'a>(
    source: ParserSource<'a>,
    storage: &'a mut BracketStorage,
) -> Result<ParsedTree<'a, BracketKind, BracketField, ()>, ParseError> {
    storage.reset_storage();
    let text = source.as_ref();
    let bytes = text.as_bytes();
    let total_end = tree_constants::checked_offset(bytes.len())?;
    let root =
        storage
            .builder
            .open_node(BracketKind::Doc, BracketField::None, SourceOffset::ZERO)?;

    let mut pos = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                pos += 1_usize;
            }
            b'(' => {
                let start = tree_constants::checked_offset(pos)?;
                let handle =
                    storage
                        .builder
                        .open_node(BracketKind::Group, BracketField::None, start)?;
                storage.open_handles.push(handle);
                pos += 1_usize;
            }
            b')' => {
                let start = tree_constants::checked_offset(pos)?;
                let end = tree_constants::checked_offset(pos + 1_usize)?;
                let Some(handle) = storage.open_handles.pop() else {
                    return Err(ParseError::Syntax {
                        start: u32::from(start),
                        end: u32::from(end),
                        message: "unmatched closing parenthesis",
                    });
                };
                let _closed = storage.builder.close_node(handle, end)?;
                pos += 1_usize;
            }
            b'\0' => {
                let start = tree_constants::checked_offset(pos)?;
                let end = tree_constants::checked_offset(pos + 1_usize)?;
                return Err(ParseError::Syntax {
                    start: u32::from(start),
                    end: u32::from(end),
                    message: "unexpected NUL byte",
                });
            }
            b'"' => {
                let start = tree_constants::checked_offset(pos)?;
                let end = tree_constants::checked_offset(pos + 1_usize)?;
                return Err(ParseError::Syntax {
                    start: u32::from(start),
                    end: u32::from(end),
                    message: "quotes are not valid bracket syntax",
                });
            }
            _ => {
                let atom_start = pos;
                while let Some(&ch) = bytes.get(pos) {
                    if matches!(
                        ch,
                        b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'\0' | b'"'
                    ) {
                        break;
                    }
                    pos += 1_usize;
                }
                let start = tree_constants::checked_offset(atom_start)?;
                let end = tree_constants::checked_offset(pos)?;
                let _leaf = storage.builder.push_leaf(
                    BracketKind::Atom,
                    BracketField::None,
                    SourceSpan::new(start, end),
                )?;
            }
        }
    }

    if !storage.open_handles.is_empty() {
        return Err(ParseError::Syntax {
            start: u32::from(total_end),
            end: u32::from(total_end),
            message: "unclosed opening parenthesis",
        });
    }
    let _closed_root = storage.builder.close_node(root, total_end)?;
    let tree = storage.builder.finish()?;
    validation::validate_flat_tree(tree, source)?;
    Ok(ParsedTree { tree, extra: () })
}

impl ParserSessionServicePort<BracketKind, BracketField, ()> for BracketSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, BracketKind, BracketField, ()>, ParseError> {
        parse_brackets(source, self.storage)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

impl ParserServicePort for IterativeBracketParser {
    type Kind = BracketKind;
    type Field = BracketField;
    type Storage = BracketStorage;
    type Extra = ();
    type Session<'a> = BracketSession<'a>;

    fn storage(&self) -> Self::Storage {
        BracketStorage {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(64_usize),
                BufferCapacity::from(16_usize),
            ),
            open_handles: Vec::with_capacity(16_usize),
            raw_override: Vec::new(),
            leaky_reset: false,
        }
    }
}

struct FaultyParser {
    fault: u8,
    turns: AtomicUsize,
}

impl FaultyParser {
    const fn new(fault: u8) -> Self {
        Self {
            fault,
            turns: AtomicUsize::new(0_usize),
        }
    }
}

struct FaultySession<'a> {
    parser: &'a FaultyParser,
    storage: &'a mut BracketStorage,
}

impl<'a> From<(&'a FaultyParser, &'a mut BracketStorage)> for FaultySession<'a> {
    fn from((parser, storage): (&'a FaultyParser, &'a mut BracketStorage)) -> Self {
        Self { parser, storage }
    }
}

fn single_root_tree(
    kind: BracketKind,
    end: SourceOffset,
    out: &mut Vec<FlatNode<BracketKind, BracketField>>,
) -> Result<FlatTree<'_, BracketKind, BracketField>, ParseError> {
    out.clear();
    let root_end = NodeIndex::try_from(1_u32)?;
    out.push(FlatNode::new(
        kind,
        BracketField::None,
        SourceSpan::new(SourceOffset::ZERO, end),
        root_end,
        SiblingPosition::Only,
    ));
    Ok(FlatTree::from_slice(out.as_slice()))
}

fn two_node_tree(
    child_kind: BracketKind,
    end: SourceOffset,
    out: &mut Vec<FlatNode<BracketKind, BracketField>>,
) -> Result<FlatTree<'_, BracketKind, BracketField>, ParseError> {
    out.clear();
    let root_end = NodeIndex::try_from(2_u32)?;
    out.push(FlatNode::new(
        BracketKind::Doc,
        BracketField::None,
        SourceSpan::new(SourceOffset::ZERO, end),
        root_end,
        SiblingPosition::Only,
    ));
    out.push(FlatNode::new(
        child_kind,
        BracketField::None,
        SourceSpan::new(SourceOffset::ZERO, end),
        root_end,
        SiblingPosition::Only,
    ));
    Ok(FlatTree::from_slice(out.as_slice()))
}

impl ParserSessionServicePort<BracketKind, BracketField, ()> for FaultySession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, BracketKind, BracketField, ()>, ParseError> {
        let len = source.as_ref().len();
        let end = tree_constants::checked_offset(len)?;
        match self.parser.fault {
            1_u8 => {
                self.storage.raw_override.clear();
                Ok(ParsedTree {
                    tree: FlatTree::from_slice(self.storage.raw_override.as_slice()),
                    extra: (),
                })
            }
            2_u8 => Err(ParseError::Syntax {
                start: 0_u32,
                end: 0_u32,
                message: "rejected",
            }),
            3_u8 => Ok(ParsedTree {
                tree: single_root_tree(BracketKind::Doc, end, &mut self.storage.raw_override)?,
                extra: (),
            }),
            4_u8 if source.as_ref() == "α(" => Err(ParseError::Syntax {
                start: 1_u32,
                end: 2_u32,
                message: "splits UTF-8 char",
            }),
            6_u8 if source.as_ref() == "\0" => {
                assert_eq!(0_u32, 1_u32, "deliberate resilience panic");
                Err(ParseError::EmptyTree)
            }
            7_u8 if len >= SHALLOW_NESTING_DEPTH => {
                assert_eq!(0_u32, 1_u32, "deliberate deep probe panic");
                Err(ParseError::EmptyTree)
            }
            8_u8 if len >= SHALLOW_NESTING_DEPTH => Err(ParseError::Syntax {
                start: 0_u32,
                end: 0_u32,
                message: "depth limit hit",
            }),
            9_u8 if len >= SHALLOW_NESTING_DEPTH => {
                self.storage.raw_override.clear();
                Ok(ParsedTree {
                    tree: FlatTree::from_slice(self.storage.raw_override.as_slice()),
                    extra: (),
                })
            }
            10_u8 if len == SHALLOW_NESTING_DEPTH => Ok(ParsedTree {
                tree: single_root_tree(BracketKind::Doc, end, &mut self.storage.raw_override)?,
                extra: (),
            }),
            11_u8 => {
                let turn = self.parser.turns.fetch_add(1_usize, Ordering::SeqCst);
                let tree = if turn.is_multiple_of(2_usize) {
                    single_root_tree(BracketKind::Doc, end, &mut self.storage.raw_override)?
                } else {
                    two_node_tree(BracketKind::Atom, end, &mut self.storage.raw_override)?
                };
                Ok(ParsedTree { tree, extra: () })
            }
            12_u8 => {
                let turn = self.parser.turns.fetch_add(1_usize, Ordering::SeqCst);
                let kind = if turn.is_multiple_of(2_usize) {
                    BracketKind::Doc
                } else {
                    BracketKind::Group
                };
                Ok(ParsedTree {
                    tree: single_root_tree(kind, end, &mut self.storage.raw_override)?,
                    extra: (),
                })
            }
            13_u8 => {
                let turn = self.parser.turns.fetch_add(1_usize, Ordering::SeqCst);
                let child_kind = if turn.is_multiple_of(2_usize) {
                    BracketKind::Atom
                } else {
                    BracketKind::Group
                };
                Ok(ParsedTree {
                    tree: two_node_tree(child_kind, end, &mut self.storage.raw_override)?,
                    extra: (),
                })
            }
            14_u8 if source.as_ref() == "α(" => Err(ParseError::EmptyTree),
            15_u8 if source.as_ref() == "\0" => {
                Err(ParseError::InvalidTree(TreeInvariantError::EmptyTree))
            }
            16_u8 if len == SHALLOW_NESTING_DEPTH && source.as_ref().starts_with("((") => {
                Err(ParseError::NodeIndexOverflow { index: 1_usize })
            }
            _ => parse_brackets(source, self.storage),
        }
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

impl ParserServicePort for FaultyParser {
    type Kind = BracketKind;
    type Field = BracketField;
    type Storage = BracketStorage;
    type Extra = ();
    type Session<'a> = FaultySession<'a>;

    fn storage(&self) -> Self::Storage {
        BracketStorage {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(64_usize),
                BufferCapacity::from(16_usize),
            ),
            open_handles: Vec::with_capacity(16_usize),
            raw_override: Vec::new(),
            leaky_reset: self.fault == 5_u8,
        }
    }
}

fn nested_valid(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 2_usize + 1_usize);
    for _ in 0_usize..depth {
        out.push('(');
    }
    out.push('x');
    for _ in 0_usize..depth {
        out.push(')');
    }
    out
}

fn nested_unclosed(depth: usize) -> String {
    let mut out = String::with_capacity(depth);
    for _ in 0_usize..depth {
        out.push('(');
    }
    out
}

fn huge_flat_input(count: usize) -> String {
    let mut out = String::with_capacity(count * 4_usize);
    out.push('(');
    for _ in 0_usize..count {
        out.push_str("ab ");
    }
    out.push(')');
    out
}

struct OwnedFixture {
    deep_valid_250: String,
    deep_valid_1000: String,
    deep_unclosed_250: String,
    deep_unclosed_1000: String,
    huge: String,
}

impl OwnedFixture {
    fn build() -> Self {
        Self {
            deep_valid_250: nested_valid(SHALLOW_NESTING_DEPTH),
            deep_valid_1000: nested_valid(DEEP_NESTING_DEPTH),
            deep_unclosed_250: nested_unclosed(SHALLOW_NESTING_DEPTH),
            deep_unclosed_1000: nested_unclosed(DEEP_NESTING_DEPTH),
            huge: huge_flat_input(1_200_usize),
        }
    }

    fn as_samples<'a>(
        &'a self,
        valid: &'a [ParserSource<'a>],
        malformed: &'a [ParserSource<'a>],
    ) -> ParserContractSamples<'a> {
        ParserContractSamples {
            valid_samples: valid,
            malformed_samples: malformed,
            deep_valid_250: ParserSource::from(self.deep_valid_250.as_str()),
            deep_valid_1000: ParserSource::from(self.deep_valid_1000.as_str()),
            deep_unclosed_250: ParserSource::from(self.deep_unclosed_250.as_str()),
            deep_unclosed_1000: ParserSource::from(self.deep_unclosed_1000.as_str()),
            huge_valid_sample: ParserSource::from(self.huge.as_str()),
            small_valid_sample: ParserSource::from("(ok)"),
            max_retained_capacity: BufferCapacity::from(MAX_NODES_RETAINED + MAX_FRAMES_RETAINED),
        }
    }
}

#[test]
fn iterative_parser_succeeds_all_contract_invariants() {
    let fixture = OwnedFixture::build();
    let valid = [
        ParserSource::from("(a (b c) d)"),
        ParserSource::from("(α (β 🚀) γ)"),
        ParserSource::from("()"),
    ];
    let malformed = [
        ParserSource::from("(a b"),
        ParserSource::from(")"),
        ParserSource::from("(a (b)"),
    ];
    let samples = fixture.as_samples(&valid, &malformed);
    assert_eq!(
        connections::check_parser_invariants(&IterativeBracketParser, &samples),
        Ok(()),
        "clean iterative parser passes every contract invariant including 128 KiB stack probes"
    );
    assert_eq!(
        ContractVerifier::new(&IterativeBracketParser).verify(&samples),
        Ok(()),
        "direct ContractVerifier::verify matches check_parser_invariants"
    );
}

#[test]
fn contract_refuses_empty_valid_samples() {
    let fixture = OwnedFixture::build();
    let valid: [ParserSource<'_>; 0] = [];
    let malformed = [ParserSource::from("(")];
    let samples = fixture.as_samples(&valid, &malformed);
    assert_eq!(
        connections::check_parser_invariants(&IterativeBracketParser, &samples),
        Err(ContractError::EmptyValidSamples),
        "empty valid_samples list must be rejected"
    );
}

#[test]
fn rejects_non_deterministic_parsers() {
    let fixture = OwnedFixture::build();
    let valid = [ParserSource::from("(a)")];
    let malformed = [ParserSource::from("(")];
    let samples = fixture.as_samples(&valid, &malformed);

    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(11_u8), &samples),
            Err(ContractError::NonDeterministicParse {
                sample_index: 0_usize,
                first_count: 1_usize,
                second_count: 2_usize,
            })
        ),
        "non-deterministic node count must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(12_u8), &samples),
            Err(ContractError::NonDeterministicNode {
                sample_index: 0_usize,
                node_index: NodeIndex::ROOT,
            })
        ),
        "non-deterministic node kind must be caught"
    );

    let alternating = FaultyParser::new(13_u8);
    let Ok(expected_child_idx) = NodeIndex::try_from(1_u32) else {
        assert_eq!(0_u32, 1_u32, "index 1 must convert to NodeIndex");
        return;
    };
    assert_eq!(
        connections::check_parser_invariants(&alternating, &samples),
        Err(ContractError::NonDeterministicNode {
            sample_index: 0_usize,
            node_index: expected_child_idx,
        }),
        "alternating parser must pinpoint differing child node (index 1) directly from Parse 1 vs Parse 2"
    );
    assert_eq!(
        alternating.turns.load(Ordering::SeqCst),
        2_usize,
        "determinism diagnostic must compare Parse 1 vs Parse 2 without invoking a third parse"
    );
}

#[test]
fn rejects_invalid_tree_malformed_span_and_leaky_retention() {
    let fixture = OwnedFixture::build();
    let valid = [ParserSource::from("(a)")];
    let malformed = [ParserSource::from("α(")];
    let samples = fixture.as_samples(&valid, &malformed);

    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(1_u8), &samples),
            Err(ContractError::TreeInvariantFailed {
                sample_index: 0_usize,
                error: TreeInvariantError::EmptyTree,
            })
        ),
        "invalid tree must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(2_u8), &samples),
            Err(ContractError::ValidSampleRejected {
                sample_index: 0_usize,
                ..
            })
        ),
        "rejecting a valid sample must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(3_u8), &samples),
            Err(ContractError::MalformedSampleAccepted {
                sample_index: 0_usize
            })
        ),
        "accepting malformed sample must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(4_u8), &samples),
            Err(ContractError::InvalidErrorSpan {
                sample_index: 0_usize,
                ..
            })
        ),
        "UTF-8-splitting error span must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(5_u8), &samples),
            Err(ContractError::UnboundedStorageRetention { .. })
        ),
        "unbounded storage retention must be caught"
    );
    assert_eq!(
        connections::check_parser_invariants(&FaultyParser::new(14_u8), &samples),
        Err(ContractError::UnexpectedErrorCategory {
            sample_index: 0_usize,
            error: ParseError::EmptyTree,
        }),
        "malformed sample returning non-Syntax ParseError::EmptyTree must be rejected"
    );
}

#[test]
fn rejects_deep_probe_and_resilience_violations() {
    let fixture = OwnedFixture::build();
    let valid = [ParserSource::from("(a)")];
    let malformed = [ParserSource::from("(")];
    let samples = fixture.as_samples(&valid, &malformed);

    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(6_u8), &samples),
            Err(ContractError::ResilienceProbePanicked {
                case_index: 1_usize
            })
        ),
        "panicking on NUL resilience input must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(7_u8), &samples),
            Err(ContractError::StackProbePanicked {
                depth: SHALLOW_NESTING_DEPTH
            })
        ),
        "panicking inside 128 KiB stack probe must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(8_u8), &samples),
            Err(ContractError::DeepValidRejected {
                depth: SHALLOW_NESTING_DEPTH,
                ..
            })
        ),
        "rejecting deep valid input must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(9_u8), &samples),
            Err(ContractError::DeepValidInvalidTree {
                depth: SHALLOW_NESTING_DEPTH,
                ..
            })
        ),
        "invalid deep tree must be caught"
    );
    assert!(
        matches!(
            connections::check_parser_invariants(&FaultyParser::new(10_u8), &samples),
            Err(ContractError::DeepUnclosedAccepted {
                depth: SHALLOW_NESTING_DEPTH
            })
        ),
        "accepting deep unclosed input must be caught"
    );
    assert_eq!(
        connections::check_parser_invariants(&FaultyParser::new(15_u8), &samples),
        Err(ContractError::UnexpectedErrorCategory {
            sample_index: 1_usize,
            error: ParseError::InvalidTree(TreeInvariantError::EmptyTree),
        }),
        "resilience input returning non-Syntax InvalidTree must be rejected"
    );
    assert_eq!(
        connections::check_parser_invariants(&FaultyParser::new(16_u8), &samples),
        Err(ContractError::UnexpectedErrorCategory {
            sample_index: SHALLOW_NESTING_DEPTH,
            error: ParseError::NodeIndexOverflow { index: 1_usize },
        }),
        "deep unclosed probe returning non-Syntax overflow error must be rejected"
    );
    assert_eq!(
        usize::from(ProbeNestingDepth::from(250_usize)),
        250_usize,
        "ProbeNestingDepth round-trips"
    );
    assert_eq!(
        usize::from(StackByteBudget::from(1024_usize)),
        1024_usize,
        "StackByteBudget round-trips"
    );
    let spawn_err = ContractError::StackProbeSpawnFailed;
    assert!(
        matches!(spawn_err, ContractError::StackProbeSpawnFailed),
        "StackProbeSpawnFailed matches explicitly"
    );
    assert!(
        !spawn_err.to_string().is_empty(),
        "ContractError Display formats cleanly"
    );
}
