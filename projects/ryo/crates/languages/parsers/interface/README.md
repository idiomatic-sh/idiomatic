# idiomatic-sh-ryo-parser

Standalone, zero-dependency flat preorder parser contract, structural invariant validator, strictly iterative O(1)-call-stack preorder walker, and reusable contract verification harness for Ryo language parsers (`idiomatic-sh-ryo-parser-<lang>`).

## Architecture

Every Ryo standalone parser crate compiles with **zero dependencies on Ryo's kernel or engine** (`ryo-kernel`, `ryo-operators`, `ryo-plan`, `ryo-ryoql`, `ryo-engine`, `ryo-language`). Instead, each parser crate depends only on `idiomatic-sh-ryo-parser` (which itself has zero external runtime dependencies — pure Rust `std`/`core`) and produces a flat, contiguous preorder AST array:

- **16-byte-friendly `FlatNode<K, F>`**: stores `start: SourceOffset`, `end: SourceOffset`, `subtree_end: NodeIndex`, `kind: K`, `field: F`, and `sibling_position: SiblingPosition` (`Only`, `First`, `Middle`, `Last`). For any 1-byte or 2-byte `K` and 1-byte `F`, `size_of::<FlatNode<K, F>>() == 16` bytes, while `first_child` and `next_sibling` remain O(1).
- **Checked indexing (`NodeIndex`, `SourceOffset`, `SourceSpan`, `SiblingLink`, `NO_NODE`)**: all coordinate conversions go through checked `TryFrom` / `checked_offset` / `checked_node_index` helpers. `FlatTree::get_node` returns `Result<&FlatNode<K, F>, TreeInvariantError>` and never fabricates silent zero-span placeholders.
- **Incremental `FlatTreeBuilder<K, F>`**: O(1) amortized `open_node` / `close_node` / `push_leaf` with incremental sibling linking, strict LIFO frame validation, and bounded capacity `reset`.
- **Pre-lend structural validator (`validate_flat_tree`)**: strictly iterative O(N) single-pass verifier checking non-emptiness, root bounds, UTF-8 character boundaries on source text, monotonic sibling spans, parent-covers-child span containment, valid `subtree_end` nesting (zero cycles), and exact `SiblingPosition` consistency.
- **Strictly iterative walker (`FlatPreorderWalk`)**: O(1) call-stack preorder traversal honoring `WalkInterest` (`SkipSubtree`, `DescendOnly`, `AncestorsOnly`, `Visit`) and `WalkControl` (`Descend`, `SkipSubtree`), invoking `leave` strictly on completed `Descend` branches (never on `SkipSubtree` or early error abort) and failing loudly with `FlatWalkError::InvalidTree` on any structural violation.
- **Stateless `ParserServicePort`**: immutable `&self` trait paired with passive caller-owned reusable `Storage` and a borrowed `Session<'a>: ParserSessionServicePort + From<(&'a Self, &'a mut Self::Storage)>` whose `parse(ParserSource<'a>) -> Result<ParsedTree<'a, K, F, E>, ParseError>`, `retained_capacity`, and `reset_storage` manage per-file parsing and bounded retention.

## Contributing a New `idiomatic-sh-ryo-parser-<lang>` Crate

1. Create a new crate under `crates/languages/parsers/grammars/<lang>/` depending only on `idiomatic-sh-ryo-parser` (zero Ryo kernel/engine dependencies).
2. Define compact `#[repr(u8)]` (or `#[repr(u16)]`) `Kind` and `Field` enums and a passive worker-local `Storage` struct.
3. Implement `ParserServicePort` on a stateless parser unit struct (`&self` only) and `ParserSessionServicePort` on its borrowed session using strictly iterative parsing (explicit heap stack, zero recursion) and `FlatTreeBuilder` + `validate_flat_tree` before returning `ParsedTree`.
4. Add a unit test calling `ryo_parser::check_parser_invariants(&MyParser, &samples)` to prove all hard parser laws automatically:
   - **128 KiB thread-stack deep-nesting probe** at depths 250 and 1,000 for both valid and unclosed malformed inputs (zero stack overflow).
   - **Pre-lend `validate_flat_tree`** verification on every accepted sample.
   - **Bounded storage reuse** (parse huge input -> `reset_storage` -> parse small input -> verify `retained_capacity() <= max_retained_capacity`).
   - **UTF-8, empty, NUL-byte, BOM, and malformed input resilience** (zero panics, valid UTF-8 diagnostic spans).
   - **Deterministic double-parse parity** across reused storage.
5. Validate your crate with `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and Tastemaker (`tm check`).

## Usage Example

```rust
use ryo_parser::{
    BufferCapacity, FlatTreeBuilder, NodeCount, ParseError, ParsedTree, ParserServicePort,
    ParserSessionServicePort, ParserSource, SourceOffset, SourceSpan, checked_offset,
    validate_flat_tree,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum MiniKind {
    Root,
    Token,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum MiniField {
    None,
}

struct MiniStorage {
    builder: FlatTreeBuilder<MiniKind, MiniField>,
}

impl MiniStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        self.builder.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.builder
            .reset(BufferCapacity::from(64_usize), BufferCapacity::from(16_usize));
    }
}

struct MiniParser;

struct MiniSession<'a> {
    storage: &'a mut MiniStorage,
}

impl<'a> From<(&'a MiniParser, &'a mut MiniStorage)> for MiniSession<'a> {
    fn from((_parser, storage): (&'a MiniParser, &'a mut MiniStorage)) -> Self {
        Self { storage }
    }
}

impl ParserSessionServicePort<MiniKind, MiniField, ()> for MiniSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, MiniKind, MiniField, ()>, ParseError> {
        self.storage.reset_storage();
        let text = source.as_ref();
        let end = checked_offset(text.len())?;
        let root =
            self.storage
                .builder
                .open_node(MiniKind::Root, MiniField::None, SourceOffset::ZERO)?;
        if !text.is_empty() {
            let _leaf = self.storage.builder.push_leaf(
                MiniKind::Token,
                MiniField::None,
                SourceSpan::new(SourceOffset::ZERO, end),
            )?;
        }
        let _closed = self.storage.builder.close_node(root, end)?;
        let tree = self.storage.builder.finish()?;
        validate_flat_tree(tree, source)?;
        Ok(ParsedTree { tree, extra: () })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

impl ParserServicePort for MiniParser {
    type Kind = MiniKind;
    type Field = MiniField;
    type Storage = MiniStorage;
    type Extra = ();
    type Session<'a> = MiniSession<'a>;

    fn storage(&self) -> Self::Storage {
        MiniStorage {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(32_usize),
                BufferCapacity::from(8_usize),
            ),
        }
    }
}

let parser = MiniParser;
let mut storage = parser.storage();
let mut session = MiniSession::from((&parser, &mut storage));
let parsed = session
    .parse(ParserSource::from("hello"))
    .expect("valid input parses");
assert_eq!(parsed.tree.node_count(), NodeCount::from(2_usize));
```
