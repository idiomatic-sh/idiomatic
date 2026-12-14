# rust conformance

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
