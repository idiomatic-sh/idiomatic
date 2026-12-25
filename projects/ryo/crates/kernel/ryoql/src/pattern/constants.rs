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
/// The `or` terminal.
pub(super) const OR: Terminal = Terminal("or");
/// Space separator between compound keyword operators.
pub(super) const SPACE: &str = " ";
/// The `in` terminal.
pub(super) const IN: Terminal = Terminal("in");
/// The `starts_with` terminal.
pub(super) const STARTS_WITH: Terminal = Terminal("starts_with");
/// The `ends_with` terminal.
pub(super) const ENDS_WITH: Terminal = Terminal("ends_with");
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
/// Project from the first binding's line start.
pub(super) const FROM_LINE: Terminal = Terminal("from_line");
/// Project through the second binding's line ending.
pub(super) const THROUGH_LINE: Terminal = Terminal("through_line");
/// The open interval between captures.
pub(super) const GAP: Terminal = Terminal("gap");
/// Identify the diagnostic by a separate witness.
pub(super) const KEYED: Terminal = Terminal("keyed");
/// Comparison operators with compound spellings before their prefixes.
pub(super) const COMPARISONS: &[Terminal] = &[
    Terminal("!="),
    Terminal("<="),
    Terminal(">="),
    Terminal("="),
    Terminal("<"),
    Terminal(">"),
    Terminal("matches"),
    Terminal("excludes"),
];
/// The `ancestor` axis.
pub(super) const ANCESTOR: Terminal = Terminal("ancestor");
/// The `before` axis.
pub(super) const BEFORE: Terminal = Terminal("before");
/// The `prev` axis.
pub(super) const PREV: Terminal = Terminal("prev");
/// The `next` axis.
pub(super) const NEXT: Terminal = Terminal("next");
/// Two binding names delimit source text.
pub(super) const BETWEEN: Terminal = Terminal("between");
/// Immediate parent.
pub(super) const PARENT: Terminal = Terminal("parent");
/// The element keyword.
pub(super) const ELEMENT: Terminal = Terminal("element");
/// The prior keyword.
pub(super) const PRIOR: Terminal = Terminal("prior");
/// The until keyword.
pub(super) const UNTIL: Terminal = Terminal("until");
/// The since keyword.
pub(super) const SINCE: Terminal = Terminal("since");
/// The `line_until` keyword.
pub(super) const LINE_UNTIL: Terminal = Terminal("line_until");
/// The except keyword.
pub(super) const EXCEPT: Terminal = Terminal("except");
/// The outside keyword.
pub(super) const OUTSIDE: Terminal = Terminal("outside");
/// Earlier trivia for the same significant ordinal.
pub(super) const LEADING: Terminal = Terminal("leading");
/// Starts after indentation only.
pub(super) const LINE_HEAD: Terminal = Terminal("line_head");
/// Affirmative predicate value.
pub(super) const YES: Terminal = Terminal("true");
/// Raw comment policy.
pub(super) const COMMENTS: &str = "comments";
/// The `void` path predicate.
pub(super) const VOID: Terminal = Terminal("void");
/// The `missing` path predicate.
pub(super) const MISSING: Terminal = Terminal("missing");
/// The `repeated` path predicate.
pub(super) const REPEATED: Terminal = Terminal("repeated");
/// The `present` path predicate.
pub(super) const PRESENT: Terminal = Terminal("present");
/// The `absent` path predicate.
pub(super) const ABSENT: Terminal = Terminal("absent");
/// Control flow predicate.
pub(super) const FLOW_PATH: Terminal = Terminal("flow_path");
/// Set difference over projected spans.
pub(super) const EXCLUDE: Terminal = Terminal("exclude");
