# idiomatic-sh-ryo-tree

Store and query the syntax of one parsed file. A worker can read a finished tree and reuse the same storage for its next parser pass.

## Domains

### locate

Translate byte offsets to one-based line and character positions in a single source file.

### numbering

Assign preorder positions and sibling ordinals while the parser emits nodes and tokens.

### tree_read

Read element structure and cached posting lists from a finished file.

### tree_text

Borrow decoded spellings, scalar properties, embedded segments and parser diagnostics.

### tree_write

Record parser events into reusable columns and publish a finished syntax tree.
