//! Structural grammar terminals.
/// A reserved grammar word.
#[derive(Clone, Copy)]
pub(super) struct Terminal(pub(super) &'static str);
/// The `pattern` terminal.
pub(super) const PATTERN: Terminal = Terminal("pattern");
/// The `step` terminal.
pub(super) const STEP: Terminal = Terminal("step");
/// The `match` terminal.
pub(super) const MATCH: Terminal = Terminal("match");
/// The `emit` terminal.
pub(super) const EMIT: Terminal = Terminal("emit");
/// The `suppress` terminal.
pub(super) const SUPPRESS: Terminal = Terminal("suppress");
/// The `through` terminal.
pub(super) const THROUGH: Terminal = Terminal("through");
/// The `node` terminal.
pub(super) const NODE: Terminal = Terminal("node");
/// The `token` terminal.
pub(super) const TOKEN: Terminal = Terminal("token");
/// The `count` terminal.
pub(super) const COUNT: Terminal = Terminal("count");
/// The `first` terminal.
pub(super) const FIRST: Terminal = Terminal("first");
/// The `last` terminal.
pub(super) const LAST: Terminal = Terminal("last");
/// The `not` terminal.
pub(super) const NOT: Terminal = Terminal("not");
/// The `exists` terminal.
pub(super) const EXISTS: Terminal = Terminal("exists");
/// The `has` terminal.
pub(super) const HAS: Terminal = Terminal("has");
/// The `contains` terminal.
pub(super) const CONTAINS: Terminal = Terminal("contains");
/// The `after` terminal.
pub(super) const AFTER: Terminal = Terminal("after");
/// The `within` terminal.
pub(super) const WITHIN: Terminal = Terminal("within");
/// The `nearest` terminal.
pub(super) const NEAREST: Terminal = Terminal("nearest");
/// The `where` terminal.
pub(super) const WHERE: Terminal = Terminal("where");
/// The `and` terminal.
pub(super) const AND: Terminal = Terminal("and");
/// The `op` terminal.
pub(super) const OP: Terminal = Terminal("op");
/// The `text` terminal.
pub(super) const TEXT: Terminal = Terminal("text");
/// The `source` terminal.
pub(super) const SOURCE: Terminal = Terminal("source");
/// The `start_line` terminal.
pub(super) const LINE: Terminal = Terminal("start_line");
/// The `span` terminal.
pub(super) const SPAN: Terminal = Terminal("span");
/// Positive byte pattern.
pub(super) const MATCHES: Terminal = Terminal("matches");
/// Negative byte pattern.
pub(super) const EXCLUDES: Terminal = Terminal("excludes");
/// Byte range projection.
pub(super) const CAPTURE: Terminal = Terminal("capture");
/// A reference to a shared definition.
pub(super) const IMPORT: Terminal = Terminal("import");
/// Origin of a typed definition.
pub(super) const FROM: Terminal = Terminal("from");
