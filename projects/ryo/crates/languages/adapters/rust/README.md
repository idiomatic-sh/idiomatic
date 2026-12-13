# idiomatic-sh-ryo-rust

Reads Rust source files and Cargo manifests for ryo: it implements `ryo_language::walk::interface::WalkUseCase` and `ryo_language::project::interface::ProjectUseCase`. It answers catalog relations from per-file trees and Cargo manifests, plus Rust's named `mention` relation; each answer is held to its fixtures by the crate's conformance suite.

## Usage

The program that links the language asks for it by name, supplying an `Instruments` implementation:

```rust
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

#[derive(Clone)]
struct Quiet;
impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _point: PointName) {}
    fn leave(&self, _start: (), _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

let rust = ryo_rust::linked(Quiet).unwrap_or_else(|err| panic!("fixed names invalid: {err}"));
assert_eq!(rust.name().as_ref(), "rust");
```

## Measurement points

The Rust provider records eight additional operations on the kit selected by `linked` or `register`.
The table uses point suffixes. The complete names include the Rust module path.

| Point | Recorded work |
| --- | --- |
| `walk::service::vocabulary` | Assemble the walk vocabulary, including grammar and field names. |
| `TokenWriterService.numeric` | Write a numeric token's properties, including decoding. |
| `NumericLiteralsService.decoded` | Decode one numeric spelling inside the writer's span. |
| `PackagesService.named` | Intern one derived name. A manifest row can require several names. |
| `DependenciesService.exactness` | Inspect a dependency's version comparators for an exact pin. |
| `RustTargetsService.crate_name` | Normalize a renamed dependency's crate name for linking. |
| `PathsService.entries_among` | Enumerate one directory from the supplied inventory. |
| `LinksService.declared_in` | Extract module declarations from one deserialized file note. |

These operations add recorder calls. Parent spans include child work, so adding their durations would count that work twice.
The historical `RustLineIndex.line_starts` and `PlatformBatch.resolve` identifiers remain stable for replay.
Plain field accessors and per-element expansion marks have no new points. Expansion adoption is measured once per segment.

## Differences from the standard

The standard is rust-analyzer's parser, pinned in `tests/fixtures/standard/` (see its README): the Rust Reference defines no tree, so the
kinds are `SyntaxKind` of `ra_ap_parser` 0.0.347 and the tree is the one that parser prints.

- None in the tree of a file. For every input pinned there (the relations' inputs, the corpus and the suite, 460 files, valid and invalid
  alike), the language's tree printed as the parser's own tests print theirs is, line for line, the pinned one: every node and token
  of the same kind and text in the same place, white space and comments included. No exception is stated.
- The parser's three markers, `TOMBSTONE`, `EOF` and `__LAST`, which no tree it builds holds, are the extra `other`; a kind of the
  language is otherwise named as the parser names its kind, in kebab case.
- `ERROR` is listed among the tokens by the parser's `SyntaxKind` and is a node in the trees it builds, around the text it could not
  read; the language names its kind `error` among its tokens, and the element is a node (it has children) all the same. The
  comparison reads node or token from the element, as the parser's tree does.
- The `error` lines of a pinned dump are not compared as tree: the errors are the `syntax_error` relation's, one row for each message
  the parser reports.
- A macro call's arguments are also read again, whatever the macro, but for the built-ins whose arguments are never code
  (`stringify!`, `concat!`, `env!`, `cfg!`, `include_str!` and the like): the whole token tree, when it opens and closes with a matching
  delimiter pair, is read as one list of expressions (an array for `vec!`; an expression, a pattern and a guard for `matches!`), and a
  call inside an argument is read the same way. A token tree that is not wholly of that grammar (items, statements, `json!` objects)
  adds nothing. Those elements are the expansion's, marked as such under their call, and not in the standard's tree, which holds the
  call's token tree only. The comparison with the standard prints the file's own tree.
- The four suite files of other editions than 2024 are left out (`tests/fixtures/corpus/NOTICE`): the language reads one edition.

## Domains


### bindings

The rust domain's `bindings` concept.

### conditions

The rust domain's `conditions` concept: how Cargo shows the platform a dependency is for.

### declarations

The rust domain's `declarations` concept.

### dependencies

The rust domain's `dependencies` concept: what a package depends on by path, as Cargo's metadata says it.

### extras

The rust domain's `extras` concept: the kinds of its trees that rust-analyzer's parser has no name for.

### `fact_extraction`

The rust domain's `fact_extraction` concept: what a file says of its modules, read from the element table the parse has built and written into the notes.

### `fact_notes`

The rust domain's `fact_notes` concept: the facts of one file as the bytes the parse leaves for the project of the same run to read, and the readers and writers of the bytes the notes are made of.

### fields

The rust domain's `fields` concept: the role of every element under its parent.

### imports

The rust domain's `imports` concept.

### labels

The rust domain's `labels` concept: the roles the grammar gives by the kind of an element alone.

### language

The rust domain's `language` concept.

### `link_state`

The rust domain's `link_state` concept: what the language hands from its resolving of the project to the readers of the manifests' relations.

### links

The rust domain's `links` concept: how the source files of a project refer to one another, and the relations that say it, one item each.


### manifests

The rust domain's `manifests` concept: the relations the manifests of a project give, one item each.

### `module_tree`

The rust domain's `module_tree` concept: the module tree of a crate, drawn from the facts of its files, and the paths a file writes resolved against it.

### nodes

The rust domain's `nodes` concept: the nodes of its trees, named as rust-analyzer's parser names its kinds.

### `package_index`

The rust domain's `package_index` concept: the packages of a repository as extents of directories, and which package holds a file.

### packages

The rust domain's `packages` concept: what the `Cargo.toml` files of a repository declare, read as Cargo reads them.

### paths

The rust domain's `paths` concept: the places of a repository's files, written from its root with `/`.

### references

The rust domain's `references` concept.

### refinements

The rust domain's `refinements` concept.

### relations

The rust domain's `relations` concept.

### `rust_targets`

The rust domain's `rust_targets` concept: the source file of every target Cargo finds in a package, by what the manifest declares and by where the files are.

### scopes

The rust domain's `scopes` concept.

### syntax

The rust domain's `syntax` concept.


### tokens

The rust domain's `tokens` concept: the tokens of its trees, named as rust-analyzer's parser names its kinds.

### workspaces

The rust domain's `workspaces` concept: which workspace holds a package, and which packages a workspace holds.
