//! Contract invariant proofs (128 KiB depth-250/1,000 probes across all Haskell nesting forms),
//! string gaps, Unicode diagnostics, comments/pragmas/CPP, and bounded worker reuse tests.

use crate::{
    CommentKind, Field, LexFlag, LexFlags, LexKind, MAX_RETAINED_CAPACITY, Mask, NodeKind,
    ParseSummary, Storage, Token, TokenMaskBits, VisualCol, WhitespacePresence,
};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::parser::interface_test;
use ryo_parser::parser::types::SessionContext;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{BufferCapacity, FlatNode, ParsedTree, ParserSource, SourceSpan};
use ryo_parser::verification::schema::{
    DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
use ryo_parser::verification::types::ParserContractSamples;
use std::thread::Builder as ThreadBuilder;

struct HaskellTestParser;

struct HaskellTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a HaskellTestParser, SessionContext<'a, Storage, V>)>
    for HaskellTestSession<'a, V>
{
    fn from((_parser, context): (&'a HaskellTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for HaskellTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ParseSummary;
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = HaskellTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ParseSummary>
    for HaskellTestSession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
        let parsed = self.storage.parse(source)?;
        if let Err(inv) = self.validator.validate_flat_tree(parsed.tree, source) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let extra = parsed.extra;
        if let Err(inv) = self.validator.validate_monotonic_spans(
            source,
            self.storage.comment_spans().iter().map(|comment| SourceSpan {
                start: comment.start,
                end: comment.end,
            }),
        ) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let tree = self.storage.tree()?;
        Ok(ParsedTree { tree, extra })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

fn parse_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
    let parsed = storage.parse(source)?;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_flat_tree(parsed.tree, source) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let extra = parsed.extra;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_monotonic_spans(
        source,
        storage.comment_spans().iter().map(|comment| SourceSpan {
            start: comment.start,
            end: comment.end,
        }),
    ) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let tree = storage.tree()?;
    Ok(ParsedTree { tree, extra })
}

/// Whether a generated deep-nesting probe closes its delimiters cleanly.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClosureMode {
    /// Every opened delimiter/construct is properly closed.
    Closed,
    /// Delimiters/constructs remain unclosed so the parser must reject cleanly.
    Unclosed,
}

fn build_nested_parens(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 2_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push('(');
    }
    src.push('1');
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push(')');
        }
    }
    src.push('\n');
    src
}

fn build_nested_lists(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 2_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push('[');
    }
    src.push('1');
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push(']');
        }
    }
    src.push('\n');
    src
}

fn build_nested_tuples(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 5_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push('(');
    }
    src.push('1');
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push_str(", 2)");
        }
    }
    src.push('\n');
    src
}

fn build_nested_let_in(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 14_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push_str("let a = 1 in ");
    }
    if mode == ClosureMode::Closed {
        src.push_str("a\n");
    } else {
        src.push_str("let b = (\n");
    }
    src
}

fn build_nested_case_of(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 22_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push_str("case 1 of { _ -> ");
    }
    src.push('1');
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push_str(" }");
        }
    }
    src.push('\n');
    src
}

fn build_nested_do(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 8_usize + 32_usize);
    src.push_str("module M where\nx = ");
    for _ in 0_usize..depth {
        src.push_str("do { ");
    }
    src.push_str("pure 1");
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push_str(" }");
        }
    }
    src.push('\n');
    src
}

fn build_nested_block_comments(depth: usize, mode: ClosureMode) -> String {
    let mut src = String::with_capacity(depth * 6_usize + 48_usize);
    for _ in 0_usize..depth {
        src.push_str("{- ");
    }
    src.push_str("comment");
    if mode == ClosureMode::Closed {
        for _ in 0_usize..depth {
            src.push_str(" -}");
        }
        src.push_str("\nmodule M where\nx = 1\n");
    }
    src
}

fn build_huge_haskell_file(funcs: usize) -> String {
    let mut src = String::with_capacity(funcs * 42_usize + 32_usize);
    src.push_str("module Huge where\n");
    for idx in 0_usize..funcs {
        src.push_str("-- note\nf");
        src.push_str(&idx.to_string());
        src.push_str(" :: Int -> Int\nf");
        src.push_str(&idx.to_string());
        src.push_str(" x = x + 1\n");
    }
    src
}

fn valid_corpus() -> [&'static str; 4] {
    [
        "module Minimal where\n",
        "\u{feff}-- | Module haddock\n{-# LANGUAGE LambdaCase #-}\nmodule Bom where\n\u{03b1} = \"hello \\\n  \\world \u{1f680}\"\n",
        r#"{-# LANGUAGE GADTs, DerivingVia, OverloadedLabels, TemplateHaskell, QuasiQuotes #-}
module KitchenSink (Tree(..), eval, module Data.List) where

import qualified Data.Map.Strict as M
import Data.List (foldl', sort)

data Tree a where
  Leaf :: a -> Tree a
  Node :: { left :: !(Tree a), right :: ~(Tree a) } -> Tree a
  deriving stock (Eq, Show)

newtype SumInt = SumInt Int
  deriving newtype (Eq, Ord)

class Pretty a where
  pretty :: a -> String
  pretty = const ""

instance Pretty Int where
  pretty = show

eval :: [Int] -> IO Int
eval xs = do
  let ys = [ x * 2 | x <- xs, x > 0 ]
  case ys of
    [] -> pure 0
    (z:zs)
      | z > 10 -> pure (z + sum zs)
      | otherwise -> pure (foldl' (+) z zs)
  where
    helper = \case
      Just v -> v
      Nothing -> 0
"#,
        "module Edge where

infixl 6 :+:
data Pair = Int :+: Int

f :: Int -> Int
f x = (# x, x #) `seq` (let { a = 1; b = 2 } in a + b)

qq = [raw|hello world|]
th = [| 1 + 2 |]
lbl = #fieldName
",
    ]
}

fn malformed_corpus() -> [&'static str; 5] {
    [
        "module M where\ns = \"unterminated \u{03bb}",
        "module M where\nx = (1 + 2\n",
        "module M where\n{- unterminated block comment",
        "module M where\nx = case 1 of { _ -> 1\n",
        "module M where\nx = [1, 2\n",
    ]
}

fn run_contract_with_nesting(
    deep_valid_250: &str,
    deep_valid_1000: &str,
    deep_unclosed_250: &str,
    deep_unclosed_1000: &str,
    huge: &str,
) {
    let valid_raw = valid_corpus();
    let valid_samples: Vec<ParserSource<'_>> = valid_raw
        .iter()
        .map(|&src| ParserSource::from(src))
        .collect();
    let malformed_raw = malformed_corpus();
    let malformed_samples: Vec<ParserSource<'_>> = malformed_raw
        .iter()
        .map(|&src| ParserSource::from(src))
        .collect();

    let samples = ParserContractSamples {
        valid_samples: valid_samples.as_slice(),
        malformed_samples: malformed_samples.as_slice(),
        deep_valid_250: ParserSource::from(deep_valid_250),
        deep_valid_1000: ParserSource::from(deep_valid_1000),
        deep_unclosed_250: ParserSource::from(deep_unclosed_250),
        deep_unclosed_1000: ParserSource::from(deep_unclosed_1000),
        huge_valid_sample: ParserSource::from(huge),
        small_valid_sample: ParserSource::from("module Small where\nx = 1\n"),
        max_retained_capacity: BufferCapacity::from(MAX_RETAINED_CAPACITY),
    };
    let outcome = std::thread::scope(|scope| {
        ThreadBuilder::new()
            .stack_size(STACK_PROBE_BYTES)
            .spawn_scoped(scope, || {
                interface_test::check_parser_invariants(&HaskellTestParser, &samples)
            })
            .expect("spawn 128 KiB stack probe")
            .join()
            .expect("128 KiB stack probe must not panic")
    });
    assert_eq!(
        outcome,
        Ok(()),
        "HaskellParser must satisfy every ryo_parser contract invariant on 128 KiB stack probes"
    );
}

#[test]
fn satisfies_parser_contract_invariants_across_all_nesting_forms() {
    assert_eq!(size_of::<FlatNode<NodeKind, Field>>(), 16_usize);
    assert_eq!(NodeKind::COUNT, 170_usize);
    assert_eq!(Field::COUNT, 85_usize);
    assert_eq!(Token::COUNT, 82_usize);
    assert_eq!(NodeKind::Variable.is_leaf(), LexFlag::Yes);
    assert_eq!(NodeKind::Apply.is_leaf(), LexFlag::No);
    let comment_bit = Token::Comment.bit_index();
    let mask = Mask::from_bits(TokenMaskBits(1_u128 << comment_bit.0));
    assert_eq!(mask.contains(Token::Comment), LexFlag::Yes);
    assert_eq!(VisualCol::FIRST, VisualCol(1_u32));
    assert_eq!(LexFlags::EMPTY, LexFlags(0_u8));

    let huge = build_huge_haskell_file(600_usize);

    run_contract_with_nesting(
        &build_nested_parens(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_parens(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_parens(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_parens(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_lists(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_lists(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_lists(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_lists(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_tuples(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_tuples(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_tuples(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_tuples(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_let_in(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_let_in(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_let_in(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_let_in(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_case_of(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_case_of(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_case_of(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_case_of(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_do(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_do(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_do(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_do(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_block_comments(SHALLOW_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_block_comments(DEEP_NESTING_DEPTH, ClosureMode::Closed),
        &build_nested_block_comments(SHALLOW_NESTING_DEPTH, ClosureMode::Unclosed),
        &build_nested_block_comments(DEEP_NESTING_DEPTH, ClosureMode::Unclosed),
        &huge,
    );
}

#[test]
fn string_gaps_comments_bom_and_unicode_diagnostics_are_handled_cleanly() {
    let mut storage = Storage::empty();
    let sample = concat!(
        "\u{feff}#!/usr/bin/env runhaskell\n",
        "{-# LANGUAGE CPP #-}\n",
        "-- | Haddock line\n",
        "-- plain comment\n",
        "#ifdef TEST\n",
        "module M where\n",
        "s = \"hello \\\n   \\world\"\n",
        "#endif\n",
    );
    let summary = storage
        .lex(ParserSource::from(sample))
        .expect("lex valid Haskell");
    assert_eq!(summary.bom_len, SourceOffset::from(3_u32));
    assert_eq!(summary.whitespace, WhitespacePresence::Present);
    assert_eq!(summary.tokens.contains(Token::Comment), LexFlag::Yes);
    assert_eq!(summary.tokens.contains(Token::Haddock), LexFlag::Yes);
    assert_eq!(summary.tokens.contains(Token::Cpp), LexFlag::Yes);
    assert_eq!(summary.tokens.contains(Token::PragmaLex), LexFlag::Yes);
    let str_tok = storage
        .tokens()
        .iter()
        .find(|tok| tok.kind == LexKind::StringLit)
        .expect("string literal token");
    assert_eq!(str_tok.has_escape(), LexFlag::Yes);
    assert!(str_tok.span().end > str_tok.span().start);
    assert!(
        storage
            .comment_spans()
            .iter()
            .any(|item| item.kind == CommentKind::Pragma && item.span().end > item.span().start)
    );
    assert!(
        storage
            .comment_spans()
            .iter()
            .any(|item| item.kind == CommentKind::Cpp)
    );

    let bad = "module M where\ns = \"unterminated \u{03bb}";
    match parse_validated(&mut storage, ParserSource::from(bad)) {
        Err(ParseError::Syntax { start, end, .. }) => {
            let start_off = usize::try_from(start).unwrap_or(usize::MAX);
            let end_off = usize::try_from(end).unwrap_or(usize::MAX);
            assert!(
                start_off <= end_off
                    && end_off <= bad.len()
                    && bad.is_char_boundary(start_off)
                    && bad.is_char_boundary(end_off),
                "unicode diagnostic span must fall on UTF-8 char boundaries"
            );
        }
        other => panic!("expected syntax rejection, got {other:?}"),
    }

    storage.reset_storage();
    assert!(storage.retained_capacity() <= BufferCapacity::from(MAX_RETAINED_CAPACITY));
}
