//! Structural grammar terminals.
/// A reserved grammar word.
#[derive(Clone, Copy)]
pub(in crate::pattern) struct Terminal(pub(in crate::pattern) &'static str);
/// The `pattern` terminal.
pub(in crate::pattern) const PATTERN: Terminal = Terminal("pattern");
/// The `step` terminal.
pub(in crate::pattern) const STEP: Terminal = Terminal("step");
/// The `const` terminal.
pub(in crate::pattern) const CONST: Terminal = Terminal("const");
/// The `_` wildcard terminal.
pub(in crate::pattern) const WILDCARD: Terminal = Terminal("_");
/// The `match` terminal.
pub(in crate::pattern) const MATCH: Terminal = Terminal("match");
/// The `emit` terminal.
pub(in crate::pattern) const EMIT: Terminal = Terminal("emit");
/// The `suppress` terminal.
pub(in crate::pattern) const SUPPRESS: Terminal = Terminal("suppress");
/// The `audit` terminal.
pub(in crate::pattern) const AUDIT: Terminal = Terminal("audit");
/// The `through` terminal.
pub(in crate::pattern) const THROUGH: Terminal = Terminal("through");
/// The `node` terminal.
pub(in crate::pattern) const NODE: Terminal = Terminal("node");
/// The `token` terminal.
pub(in crate::pattern) const TOKEN: Terminal = Terminal("token");
/// The `file` structural root terminal.
pub(in crate::pattern) const FILE: Terminal = Terminal("file");
/// The `line` structural line terminal.
pub(in crate::pattern) const LINE_CLASS: Terminal = Terminal("line");
/// The `count` terminal.
pub(in crate::pattern) const COUNT: Terminal = Terminal("count");
/// The `first` terminal.
pub(in crate::pattern) const FIRST: Terminal = Terminal("first");
/// The `last` terminal.
pub(in crate::pattern) const LAST: Terminal = Terminal("last");
/// The `not` terminal.
pub(in crate::pattern) const NOT: Terminal = Terminal("not");
/// The `exists` terminal.
pub(in crate::pattern) const EXISTS: Terminal = Terminal("exists");
/// The `has` terminal.
pub(in crate::pattern) const HAS: Terminal = Terminal("has");
/// The `contains` terminal.
pub(in crate::pattern) const CONTAINS: Terminal = Terminal("contains");
/// The `contains_self` inclusive descendant terminal.
pub(in crate::pattern) const CONTAINS_SELF: Terminal = Terminal("contains_self");
/// The `after` terminal.
pub(in crate::pattern) const AFTER: Terminal = Terminal("after");
/// Keyed sibling property selector (`after ... by <prop>`).
pub(in crate::pattern) const BY: Terminal = Terminal("by");
/// The `within` terminal.
pub(in crate::pattern) const WITHIN: Terminal = Terminal("within");
/// The `nearest` terminal.
pub(in crate::pattern) const NEAREST: Terminal = Terminal("nearest");
/// The `declaration` semantic navigation terminal (use -> lexical declaration).
pub(in crate::pattern) const DECLARATION: Terminal = Terminal("declaration");
/// The `shadowed` semantic navigation terminal (inner -> shadowed outer binding).
pub(in crate::pattern) const SHADOWED: Terminal = Terminal("shadowed");
/// The `where` terminal.
pub(in crate::pattern) const WHERE: Terminal = Terminal("where");
/// The `and` terminal.
pub(in crate::pattern) const AND: Terminal = Terminal("and");
/// The `or` terminal.
pub(in crate::pattern) const OR: Terminal = Terminal("or");
/// Space separator between compound keyword operators.
pub(in crate::pattern) const SPACE: &str = " ";
/// The `in` terminal.
pub(in crate::pattern) const IN: Terminal = Terminal("in");
/// The `starts_with` terminal.
pub(in crate::pattern) const STARTS_WITH: Terminal = Terminal("starts_with");
/// The `ends_with` terminal.
pub(in crate::pattern) const ENDS_WITH: Terminal = Terminal("ends_with");
/// The `glob` terminal.
pub(in crate::pattern) const GLOB: Terminal = Terminal("glob");
/// The `op` terminal.
pub(in crate::pattern) const OP: Terminal = Terminal("op");
/// The `text` terminal.
pub(in crate::pattern) const TEXT: Terminal = Terminal("text");
/// The `source` terminal.
pub(in crate::pattern) const SOURCE: Terminal = Terminal("source");
/// The `start_line` terminal.
pub(in crate::pattern) const LINE: Terminal = Terminal("start_line");
/// The `span` terminal.
pub(in crate::pattern) const SPAN: Terminal = Terminal("span");
/// Positive byte pattern.
pub(in crate::pattern) const MATCHES: Terminal = Terminal("matches");
/// Negative byte pattern.
pub(in crate::pattern) const EXCLUDES: Terminal = Terminal("excludes");
/// Byte range projection.
pub(in crate::pattern) const CAPTURE: Terminal = Terminal("capture");
/// A reference to a shared definition.
pub(in crate::pattern) const IMPORT: Terminal = Terminal("import");
/// Origin of a typed definition.
pub(in crate::pattern) const FROM: Terminal = Terminal("from");
/// Project through the second binding's line ending.
pub(in crate::pattern) const THROUGH_LINE: Terminal = Terminal("through_line");
/// The open interval between captures.
pub(in crate::pattern) const GAP: Terminal = Terminal("gap");
/// Identify the diagnostic by a separate witness.
pub(in crate::pattern) const KEYED: Terminal = Terminal("keyed");
/// Inline equality comparison operator.
pub(in crate::pattern) const INLINE_EQ: Terminal = Terminal("=");
/// Inline inequality comparison operator.
pub(in crate::pattern) const INLINE_NE: Terminal = Terminal("!=");
/// Inline comparison operators ordered with compound spellings before prefixes.
pub(in crate::pattern) const INLINE_OPS: &[Terminal] = &[
    INLINE_NE,
    Terminal("<="),
    Terminal(">="),
    INLINE_EQ,
    Terminal("<"),
    Terminal(">"),
];
/// Comparison operators with compound spellings before their prefixes.
pub(in crate::pattern) const COMPARISONS: &[Terminal] = &[
    INLINE_NE,
    Terminal("<="),
    Terminal(">="),
    INLINE_EQ,
    Terminal("<"),
    Terminal(">"),
    Terminal("matches"),
    Terminal("excludes"),
];
/// The `ancestor` axis.
pub(in crate::pattern) const ANCESTOR: Terminal = Terminal("ancestor");
/// The `before` axis.
pub(in crate::pattern) const BEFORE: Terminal = Terminal("before");
/// The `prev` axis.
pub(in crate::pattern) const PREV: Terminal = Terminal("prev");
/// The `next` axis.
pub(in crate::pattern) const NEXT: Terminal = Terminal("next");
/// Two binding names delimit source text.
pub(in crate::pattern) const BETWEEN: Terminal = Terminal("between");
/// Immediate parent.
pub(in crate::pattern) const PARENT: Terminal = Terminal("parent");
/// The element keyword.
pub(in crate::pattern) const ELEMENT: Terminal = Terminal("element");
/// The prior keyword.
pub(in crate::pattern) const PRIOR: Terminal = Terminal("prior");
/// The until keyword.
pub(in crate::pattern) const UNTIL: Terminal = Terminal("until");
/// The since keyword.
pub(in crate::pattern) const SINCE: Terminal = Terminal("since");
/// The `line_until` keyword.
pub(in crate::pattern) const LINE_UNTIL: Terminal = Terminal("line_until");
/// The except keyword.
pub(in crate::pattern) const EXCEPT: Terminal = Terminal("except");
/// The outside keyword.
pub(in crate::pattern) const OUTSIDE: Terminal = Terminal("outside");
/// The inside keyword.
pub(in crate::pattern) const INSIDE: Terminal = Terminal("inside");
/// The `leading_gap` whitespace boundary function.
pub(in crate::pattern) const LEADING_GAP: Terminal = Terminal("leading_gap");
/// The `trailing_gap` whitespace boundary function.
pub(in crate::pattern) const TRAILING_GAP: Terminal = Terminal("trailing_gap");
/// The `ancestor_count` depth metric function.
pub(in crate::pattern) const ANCESTOR_COUNT: Terminal = Terminal("ancestor_count");
/// The `child_count` direct-child metric function.
pub(in crate::pattern) const CHILD_COUNT: Terminal = Terminal("child_count");
/// Earlier trivia for the same significant ordinal.
pub(in crate::pattern) const LEADING: Terminal = Terminal("leading");
/// Starts after indentation only.
pub(in crate::pattern) const LINE_HEAD: Terminal = Terminal("line_head");
/// Affirmative predicate value.
pub(in crate::pattern) const YES: Terminal = Terminal("true");
/// Raw comment policy.
pub(in crate::pattern) const COMMENTS: &str = "comments";
/// The `void` path predicate.
pub(in crate::pattern) const VOID: Terminal = Terminal("void");
/// The `missing` path predicate.
pub(in crate::pattern) const MISSING: Terminal = Terminal("missing");
/// The `repeated` path predicate.
pub(in crate::pattern) const REPEATED: Terminal = Terminal("repeated");
/// The `present` path predicate.
pub(in crate::pattern) const PRESENT: Terminal = Terminal("present");
/// The `absent` path predicate.
pub(in crate::pattern) const ABSENT: Terminal = Terminal("absent");
/// Control flow predicate.
pub(in crate::pattern) const FLOW_PATH: Terminal = Terminal("flow_path");
/// Set difference over projected spans.
pub(in crate::pattern) const EXCLUDE: Terminal = Terminal("exclude");
/// Parameter declaration keyword (`param <name>: <type>;`).
pub(in crate::pattern) const PARAM: Terminal = Terminal("param");
/// Parameter list type keyword (`list<text>` / `list<number>`).
pub(in crate::pattern) const LIST: Terminal = Terminal("list");
/// Parameter numeric type keyword (`number`).
pub(in crate::pattern) const NUMBER_TYPE: Terminal = Terminal("number");
/// Stage-1 summary row extraction keyword (`extract <relation> (...);`).
pub(in crate::pattern) const EXTRACT: Terminal = Terminal("extract");
/// Stage-2 multi-file / hosted-relation comparison keyword (`compare ...`).
pub(in crate::pattern) const COMPARE: Terminal = Terminal("compare");
/// Directed-graph cycle predicate keyword (`cyclic(...)`).
pub(in crate::pattern) const CYCLIC: Terminal = Terminal("cyclic");
/// Optional distinct-column modifier inside `count(d in rel distinct col where ...)`.
pub(in crate::pattern) const DISTINCT: Terminal = Terminal("distinct");
