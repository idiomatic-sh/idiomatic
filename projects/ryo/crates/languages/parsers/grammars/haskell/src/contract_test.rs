//! Contract invariant proofs (128 KiB depth-250/1,000 probes across all Haskell nesting forms),
//! string gaps, Unicode diagnostics, comments/pragmas/CPP, and bounded worker reuse tests.

use crate::{
    HaskellCommentKind, HaskellField, HaskellFlag, HaskellLexFlags, HaskellLexKind,
    HaskellNodeKind, HaskellParseSummary, HaskellParserStorage, HaskellTokenKind, HaskellTokenMask,
    HaskellTokenMaskBits, HaskellWhitespacePresence, MAX_RETAINED_CAPACITY, VisualCol,
};
use ryo_parser::{
    BufferCapacity, DEEP_NESTING_DEPTH, FlatNode, ParseError, ParsedTree, ParserContractSamples,
    ParserServicePort, ParserSessionServicePort, ParserSource, SHALLOW_NESTING_DEPTH, SourceOffset,
};

struct HaskellTestParser;

struct HaskellTestSession<'a>(&'a mut HaskellParserStorage);

impl<'a> From<(&'a HaskellTestParser, &'a mut HaskellParserStorage)> for HaskellTestSession<'a> {
    fn from((_parser, storage): (&'a HaskellTestParser, &'a mut HaskellParserStorage)) -> Self {
        Self(storage)
    }
}

impl ParserServicePort for HaskellTestParser {
    type Kind = HaskellNodeKind;
    type Field = HaskellField;
    type Storage = HaskellParserStorage;
    type Extra = HaskellParseSummary;
    type Session<'a> = HaskellTestSession<'a>;

    fn storage(&self) -> Self::Storage {
        HaskellParserStorage::empty()
    }
}

impl ParserSessionServicePort<HaskellNodeKind, HaskellField, HaskellParseSummary>
    for HaskellTestSession<'_>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, HaskellNodeKind, HaskellField, HaskellParseSummary>, ParseError>
    {
        self.0.parse(source)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.0.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.0.reset_storage();
    }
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
    let outcome = ryo_parser::check_parser_invariants(&HaskellTestParser, &samples);
    assert_eq!(
        outcome,
        Ok(()),
        "HaskellParser must satisfy every ryo_parser contract invariant on 128 KiB stack probes"
    );
}

#[test]
fn satisfies_parser_contract_invariants_across_all_nesting_forms() {
    assert_eq!(
        size_of::<FlatNode<HaskellNodeKind, HaskellField>>(),
        16_usize
    );
    assert_eq!(HaskellNodeKind::COUNT, 170_usize);
    assert_eq!(HaskellField::COUNT, 85_usize);
    assert_eq!(HaskellTokenKind::COUNT, 82_usize);
    assert_eq!(HaskellNodeKind::Variable.is_leaf(), HaskellFlag::Yes);
    assert_eq!(HaskellNodeKind::Apply.is_leaf(), HaskellFlag::No);
    let comment_bit = HaskellTokenKind::Comment.bit_index();
    let mask = HaskellTokenMask::from_bits(HaskellTokenMaskBits(1_u128 << comment_bit.0));
    assert_eq!(mask.contains(HaskellTokenKind::Comment), HaskellFlag::Yes);
    assert_eq!(VisualCol::FIRST, VisualCol(1_u32));
    assert_eq!(HaskellLexFlags::EMPTY, HaskellLexFlags(0_u8));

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
    let mut storage = HaskellParserStorage::empty();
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
    assert_eq!(summary.whitespace, HaskellWhitespacePresence::Present);
    assert_eq!(
        summary.tokens.contains(HaskellTokenKind::Comment),
        HaskellFlag::Yes
    );
    assert_eq!(
        summary.tokens.contains(HaskellTokenKind::Haddock),
        HaskellFlag::Yes
    );
    assert_eq!(
        summary.tokens.contains(HaskellTokenKind::Cpp),
        HaskellFlag::Yes
    );
    assert_eq!(
        summary.tokens.contains(HaskellTokenKind::PragmaLex),
        HaskellFlag::Yes
    );
    let str_tok = storage
        .tokens()
        .iter()
        .find(|tok| tok.kind == HaskellLexKind::StringLit)
        .expect("string literal token");
    assert_eq!(str_tok.has_escape(), HaskellFlag::Yes);
    assert!(str_tok.span().end > str_tok.span().start);
    assert!(
        storage
            .comment_spans()
            .iter()
            .any(|item| item.kind == HaskellCommentKind::Pragma
                && item.span().end > item.span().start)
    );
    assert!(
        storage
            .comment_spans()
            .iter()
            .any(|item| item.kind == HaskellCommentKind::Cpp)
    );

    let bad = "module M where\ns = \"unterminated \u{03bb}";
    match storage.parse(ParserSource::from(bad)) {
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
