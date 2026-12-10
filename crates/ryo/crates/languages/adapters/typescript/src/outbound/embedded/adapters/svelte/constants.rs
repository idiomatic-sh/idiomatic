// the vue and svelte adapters of the `embedded` port each scan their own markup for its script blocks: neither may name the other's constants (adapter-owns-no-adapter), and a markup tag is no concept of the language's domain
//! The text the svelte adapter reads with.

/// The ending of the paths of the files this adapter reads.
pub(super) const EXTENSION: &str = ".svelte";
/// What opens a Svelte script tag.
pub(super) const SVELTE_OPEN: &str = "<script";
/// What closes a Svelte script block.
pub(super) const SVELTE_CLOSE: &str = "</script>";
/// What opens a Svelte markup comment, inside which a script tag is not one.
pub(super) const SVELTE_COMMENT_OPEN: &str = "<!--";
/// What closes a Svelte markup comment.
pub(super) const SVELTE_COMMENT_CLOSE: &str = "-->";
/// What ends an opening Svelte tag.
pub(super) const SVELTE_TAG_END: &str = ">";
/// What a self-closing Svelte tag ends its attributes with: such a tag holds no block.
pub(super) const SVELTE_SELF_CLOSE: &str = "/";
/// The Svelte attribute that names the language of a script block.
pub(super) const SVELTE_LANG: &str = "lang";
/// The Svelte `lang` value of a TypeScript block.
pub(super) const SVELTE_TYPESCRIPT: &str = "ts";
/// The Svelte `lang` value of a TypeScript block with JSX.
pub(super) const SVELTE_TSX: &str = "tsx";
