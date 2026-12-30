//! Canonical identifiers, prelude source, wire tags, field keys, and diagnostic labels.

use crate::types::{ContextLabel, DictKey, WireTag};

/// Stable lowercase adapter identifier baked into derived cache keys.
pub(crate) const ADAPTER_ID: &str = "starlark";
/// Canonical file extension handled by the Starlark binding adapter.
pub(crate) const FILE_EXTENSION: &str = ".star";
/// Logical filename assigned to the built-in Starlark prelude module.
pub(crate) const PRELUDE_PATH: &str = "<ryo-starlark-prelude>";
/// Built-in 5-concept Starlark prelude source text.
pub(crate) const PRELUDE_SOURCE: &str = include_str!("prelude.star");

/// Global variable name injected into entry modules carrying typed host parameters.
pub(crate) const PARAMS_GLOBAL: &str = "params";
/// Top-level export read by `load_queries` and fallback export read by `load_multi_queries`.
pub(crate) const EXPORT_QUERY: &str = "QUERY";
/// Top-level export preferred by `load_multi_queries`.
pub(crate) const EXPORT_MULTI_QUERY: &str = "MULTI_QUERY";

/// Discriminator key carried by every prelude-constructed Starlark dict.
pub(crate) const KEY_TAG: DictKey = DictKey("_t");
/// Dict key holding kind selection or kind lists.
pub(crate) const KEY_KINDS: DictKey = DictKey("kinds");
/// Dict key holding optional capture binding name.
pub(crate) const KEY_BIND: DictKey = DictKey("bind");
/// Dict key holding inline anchor tests.
pub(crate) const KEY_TESTS: DictKey = DictKey("tests");
/// Dict key holding outgoing edges.
pub(crate) const KEY_EDGES: DictKey = DictKey("edges");
/// Dict key holding line scope filter.
pub(crate) const KEY_SCOPE: DictKey = DictKey("scope");
/// Dict key holding navigation axis spelling.
pub(crate) const KEY_AXIS: DictKey = DictKey("axis");
/// Dict key holding target anchor or capture.
pub(crate) const KEY_TARGET: DictKey = DictKey("target");
/// Dict key holding quantifier seal.
pub(crate) const KEY_SEAL: DictKey = DictKey("seal");
/// Dict key holding structural field name.
pub(crate) const KEY_FIELD: DictKey = DictKey("field");
/// Dict key holding single wrapper-step path.
pub(crate) const KEY_THROUGH: DictKey = DictKey("through");
/// Dict key holding multi-branch wrapper-step path.
pub(crate) const KEY_THROUGH_ANY: DictKey = DictKey("through_any");
/// Dict key holding barrier kind list.
pub(crate) const KEY_OUTSIDE: DictKey = DictKey("outside");
/// Dict key holding explicit sibling join key or keyed extent capture.
pub(crate) const KEY_KEY: DictKey = DictKey("key");
/// Dict key holding wrapper kind name.
pub(crate) const KEY_WRAPPER_KIND: DictKey = DictKey("wrapper_kind");
/// Dict key holding single syntax kind name.
pub(crate) const KEY_KIND: DictKey = DictKey("kind");
/// Dict key holding sibling capture handle.
pub(crate) const KEY_SIBLING: DictKey = DictKey("sibling");
/// Dict key holding owner capture handle.
pub(crate) const KEY_OWNER: DictKey = DictKey("owner");
/// Dict key holding property name.
pub(crate) const KEY_PROP: DictKey = DictKey("prop");
/// Dict key holding comparison operator spelling.
pub(crate) const KEY_OP: DictKey = DictKey("op");
/// Dict key holding scalar value operand.
pub(crate) const KEY_VALUE: DictKey = DictKey("value");
/// Dict key holding list of scalar operands.
pub(crate) const KEY_VALUES: DictKey = DictKey("values");
/// Dict key holding set membership polarity.
pub(crate) const KEY_MEMBERSHIP: DictKey = DictKey("membership");
/// Dict key holding regex polarity.
pub(crate) const KEY_POLARITY: DictKey = DictKey("polarity");
/// Dict key holding regex pattern string.
pub(crate) const KEY_PATTERN: DictKey = DictKey("pattern");
/// Dict key holding enclosing capture name in join tests or span extents.
pub(crate) const KEY_OTHER: DictKey = DictKey("other");
/// Dict key holding property on enclosing capture in join tests.
pub(crate) const KEY_OTHER_PROP: DictKey = DictKey("other_prop");
/// Dict key holding property on current anchor in join tests.
pub(crate) const KEY_SELF_PROP: DictKey = DictKey("self_prop");
/// Dict key holding repetition count.
pub(crate) const KEY_N: DictKey = DictKey("n");
/// Dict key holding capture handle.
pub(crate) const KEY_CAPTURE: DictKey = DictKey("capture");
/// Dict key holding tuple expression items.
pub(crate) const KEY_ITEMS: DictKey = DictKey("items");
/// Dict key holding constant tuple set rows.
pub(crate) const KEY_ROWS: DictKey = DictKey("rows");
/// Dict key holding first binary operand.
pub(crate) const KEY_A: DictKey = DictKey("a");
/// Dict key holding second binary operand.
pub(crate) const KEY_B: DictKey = DictKey("b");
/// Dict key holding unary child expression.
pub(crate) const KEY_EXPR: DictKey = DictKey("expr");
/// Dict key holding window series operand.
pub(crate) const KEY_SERIES: DictKey = DictKey("series");
/// Dict key holding `path_before` target kinds.
pub(crate) const KEY_TARGETS: DictKey = DictKey("targets");
/// Dict key holding `path_before` child kind.
pub(crate) const KEY_CHILD: DictKey = DictKey("child");
/// Dict key holding `path_before` parent kind.
pub(crate) const KEY_PARENT: DictKey = DictKey("parent");
/// Dict key holding flow step index.
pub(crate) const KEY_STEP_INDEX: DictKey = DictKey("step_index");
/// Dict key holding flow operator spelling.
pub(crate) const KEY_OPERATOR: DictKey = DictKey("operator");
/// Dict key holding flow step operators list.
pub(crate) const KEY_OPERATORS: DictKey = DictKey("operators");
/// Dict key holding flow selector mode.
pub(crate) const KEY_SELECTION: DictKey = DictKey("selection");
/// Dict key holding `path_count` occurrence test.
pub(crate) const KEY_TEST: DictKey = DictKey("test");
/// Dict key holding `path_count` instruction selectors.
pub(crate) const KEY_SELECTORS: DictKey = DictKey("selectors");
/// Dict key holding left comparison operand.
pub(crate) const KEY_LEFT: DictKey = DictKey("left");
/// Dict key holding right comparison operand.
pub(crate) const KEY_RIGHT: DictKey = DictKey("right");
/// Dict key holding disjunctive branches.
pub(crate) const KEY_BRANCHES: DictKey = DictKey("branches");
/// Dict key holding clause root anchor.
pub(crate) const KEY_ROOT: DictKey = DictKey("root");
/// Dict key holding clause Stage-0 file filter.
pub(crate) const KEY_FILES: DictKey = DictKey("files");
/// Dict key holding clause conjunctive conditions.
pub(crate) const KEY_WHERE: DictKey = DictKey("where");
/// Dict key holding clause disjunctive condition groups.
pub(crate) const KEY_OR_GROUPS: DictKey = DictKey("or_groups");
/// Dict key holding arm or extract structural clause.
pub(crate) const KEY_CLAUSE: DictKey = DictKey("clause");
/// Dict key holding primary capture name.
pub(crate) const KEY_PRIMARY: DictKey = DictKey("primary");
/// Dict key holding emit extent specification.
pub(crate) const KEY_EXTENT: DictKey = DictKey("extent");
/// Dict key holding suppression policy.
pub(crate) const KEY_SUPPRESS: DictKey = DictKey("suppress");
/// Dict key holding start capture or bound.
pub(crate) const KEY_START: DictKey = DictKey("start");
/// Dict key holding end capture or bound.
pub(crate) const KEY_END: DictKey = DictKey("end");
/// Dict key holding scoped suppression argument.
pub(crate) const KEY_ARG: DictKey = DictKey("arg");
/// Dict key holding comment suppression rule identifiers.
pub(crate) const KEY_RULES: DictKey = DictKey("rules");
/// Dict key holding comment suppression directive regex.
pub(crate) const KEY_DIRECTIVE: DictKey = DictKey("directive");
/// Dict key holding comment suppression entry regex.
pub(crate) const KEY_ENTRY: DictKey = DictKey("entry");
/// Dict key holding query rule arms.
pub(crate) const KEY_ARMS: DictKey = DictKey("arms");
/// Dict key holding column or payload field name.
pub(crate) const KEY_NAME: DictKey = DictKey("name");
/// Dict key holding relation name.
pub(crate) const KEY_RELATION: DictKey = DictKey("relation");
/// Dict key holding extract column specifications.
pub(crate) const KEY_COLUMNS: DictKey = DictKey("columns");
/// Dict key holding compare binding alias.
pub(crate) const KEY_ALIAS: DictKey = DictKey("alias");
/// Dict key holding compare column name.
pub(crate) const KEY_COLUMN: DictKey = DictKey("column");
/// Dict key holding compare inner binding.
pub(crate) const KEY_BINDING: DictKey = DictKey("binding");
/// Dict key holding compare inner predicate.
pub(crate) const KEY_PRED: DictKey = DictKey("pred");
/// Dict key holding compare count rhs expression.
pub(crate) const KEY_RHS: DictKey = DictKey("rhs");
/// Dict key holding compare count distinct column.
pub(crate) const KEY_DISTINCT: DictKey = DictKey("distinct");
/// Dict key holding cyclic edge relation name.
pub(crate) const KEY_EDGE_RELATION: DictKey = DictKey("edge_relation");
/// Dict key holding cyclic source column name.
pub(crate) const KEY_SRC: DictKey = DictKey("src");
/// Dict key holding cyclic destination column name.
pub(crate) const KEY_DST: DictKey = DictKey("dst");
/// Dict key holding cyclic start vertex expression.
pub(crate) const KEY_FROM_EXPR: DictKey = DictKey("from_expr");
/// Dict key holding cyclic target vertex expression.
pub(crate) const KEY_TO_EXPR: DictKey = DictKey("to_expr");
/// Dict key holding compare clause bindings.
pub(crate) const KEY_BINDINGS: DictKey = DictKey("bindings");
/// Dict key holding compare clause predicate.
pub(crate) const KEY_PREDICATE: DictKey = DictKey("predicate");
/// Dict key holding compare anchor alias.
pub(crate) const KEY_ANCHOR_ALIAS: DictKey = DictKey("anchor_alias");
/// Dict key holding compare anchor column.
pub(crate) const KEY_ANCHOR_COL: DictKey = DictKey("anchor_col");
/// Dict key holding compare payload fields.
pub(crate) const KEY_FIELDS: DictKey = DictKey("fields");
/// Dict key holding `multi_query` Stage-1 match query.
pub(crate) const KEY_MATCH: DictKey = DictKey("match");
/// Dict key holding `multi_query` Stage-1 extract clauses.
pub(crate) const KEY_EXTRACTS: DictKey = DictKey("extracts");
/// Dict key holding `multi_query` Stage-2 compare clauses.
pub(crate) const KEY_COMPARES: DictKey = DictKey("compares");

/// `FileFilter` key for included path globs.
pub(crate) const KEY_PATH_GLOBS: DictKey = DictKey("path_globs");
/// `FileFilter` key for excluded path globs.
pub(crate) const KEY_EXCLUDE_PATH_GLOBS: DictKey = DictKey("exclude_path_globs");
/// `FileFilter` key for path regex matches.
pub(crate) const KEY_PATH_MATCHES: DictKey = DictKey("path_matches");
/// `FileFilter` key for path regex exclusions.
pub(crate) const KEY_PATH_EXCLUDES: DictKey = DictKey("path_excludes");
/// `FileFilter` key for path prefixes.
pub(crate) const KEY_PATH_PREFIXES: DictKey = DictKey("path_prefixes");
/// `FileFilter` key for path suffixes.
pub(crate) const KEY_PATH_SUFFIXES: DictKey = DictKey("path_suffixes");
/// `FileFilter` key for executable flag filter.
pub(crate) const KEY_EXECUTABLE: DictKey = DictKey("executable");
/// `FileFilter` key for readable flag filter.
pub(crate) const KEY_READABLE: DictKey = DictKey("readable");
/// `FileFilter` key for module globs.
pub(crate) const KEY_MODULE_GLOBS: DictKey = DictKey("module_globs");

/// `KindSelection::Any` wire tag.
pub(crate) const TAG_KIND_ANY: WireTag<'static> = WireTag("kind_any");
/// `KindSelection::Only` wire tag.
pub(crate) const TAG_KIND_ONLY: WireTag<'static> = WireTag("kind_only");
/// `KindSelection::Except` wire tag.
pub(crate) const TAG_KIND_EXCEPT: WireTag<'static> = WireTag("kind_except");
/// `FileFilter` wire tag.
pub(crate) const TAG_FILE_FILTER: WireTag<'static> = WireTag("file_filter");
/// `Shape::Node` wire tag.
pub(crate) const TAG_NODE: WireTag<'static> = WireTag("node");
/// `Shape::Element` wire tag.
pub(crate) const TAG_ELEMENT: WireTag<'static> = WireTag("element");
/// `Shape::Token` wire tag.
pub(crate) const TAG_TOKEN: WireTag<'static> = WireTag("token");
/// `Shape::Line` wire tag.
pub(crate) const TAG_LINE: WireTag<'static> = WireTag("line");
/// `Shape::File` wire tag.
pub(crate) const TAG_FILE: WireTag<'static> = WireTag("file");
/// `LineScope::Outside` and `ContextPath::Outside` wire tag.
pub(crate) const TAG_OUTSIDE: WireTag<'static> = WireTag("outside");
/// `LineScope::Inside` wire tag.
pub(crate) const TAG_INSIDE: WireTag<'static> = WireTag("inside");
/// `LineEdge` wire tag.
pub(crate) const TAG_LINE_EDGE: WireTag<'static> = WireTag("line_edge");
/// `ContextEdge` wire tag.
pub(crate) const TAG_EDGE: WireTag<'static> = WireTag("edge");
/// `EdgeSeal::Count` wire tag.
pub(crate) const TAG_SEAL_COUNT: WireTag<'static> = WireTag("seal_count");
/// `EdgeSeal::MoreThan` wire tag.
pub(crate) const TAG_SEAL_MORE_THAN: WireTag<'static> = WireTag("seal_more_than");
/// `ContextPath::Through` wire tag.
pub(crate) const TAG_PATH_THROUGH: WireTag<'static> = WireTag("path_through");
/// `WrapperBranchSpec` wire tag.
pub(crate) const TAG_WRAPPER_BRANCH: WireTag<'static> = WireTag("wrapper_branch");
/// `QueryEdgeKeySpec::By` wire tag.
pub(crate) const TAG_KEY_BY: WireTag<'static> = WireTag("key_by");

/// `FactInlineTest::Text` wire tag.
pub(crate) const TAG_FACT_TEXT: WireTag<'static> = WireTag("fact_text");
/// `FactInlineTest::TextSet` wire tag.
pub(crate) const TAG_FACT_TEXT_SET: WireTag<'static> = WireTag("fact_text_set");
/// `FactInlineTest::Number` wire tag.
pub(crate) const TAG_FACT_NUM: WireTag<'static> = WireTag("fact_num");
/// `FactInlineTest::Pattern` wire tag.
pub(crate) const TAG_FACT_PATTERN: WireTag<'static> = WireTag("fact_pattern");
/// Join test wire tag.
pub(crate) const TAG_JOIN_TEST: WireTag<'static> = WireTag("join_test");
/// `NodeTest::Tag` wire tag.
pub(crate) const TAG_TEST_TAG: WireTag<'static> = WireTag("test_tag");
/// `NodeTest::Op` wire tag.
pub(crate) const TAG_TEST_OP: WireTag<'static> = WireTag("test_op");
/// `NodeTest::ExcludeOp` wire tag.
pub(crate) const TAG_TEST_EXCLUDE_OP: WireTag<'static> = WireTag("test_exclude_op");
/// Text equality test wire tag.
pub(crate) const TAG_TEST_TEXT: WireTag<'static> = WireTag("test_text");
/// Text set inclusion test wire tag.
pub(crate) const TAG_TEST_TEXT_IN: WireTag<'static> = WireTag("test_text_in");
/// Text set exclusion test wire tag.
pub(crate) const TAG_TEST_TEXT_NOT_IN: WireTag<'static> = WireTag("test_text_not_in");
/// `StartsWith` test wire tag.
pub(crate) const TAG_TEST_STARTS_WITH: WireTag<'static> = WireTag("test_starts_with");
/// `NotStartsWith` test wire tag.
pub(crate) const TAG_TEST_NOT_STARTS_WITH: WireTag<'static> = WireTag("test_not_starts_with");
/// `EndsWith` test wire tag.
pub(crate) const TAG_TEST_ENDS_WITH: WireTag<'static> = WireTag("test_ends_with");
/// `NotEndsWith` test wire tag.
pub(crate) const TAG_TEST_NOT_ENDS_WITH: WireTag<'static> = WireTag("test_not_ends_with");
/// `Line` test wire tag.
pub(crate) const TAG_TEST_LINE: WireTag<'static> = WireTag("test_line");
/// `LineHead` test wire tag.
pub(crate) const TAG_TEST_LINE_HEAD: WireTag<'static> = WireTag("test_line_head");
/// `Matches` regex test wire tag.
pub(crate) const TAG_TEST_MATCHES: WireTag<'static> = WireTag("test_matches");
/// `Excludes` regex test wire tag.
pub(crate) const TAG_TEST_EXCLUDES: WireTag<'static> = WireTag("test_excludes");
/// `Capture` regex test wire tag.
pub(crate) const TAG_TEST_CAPTURE: WireTag<'static> = WireTag("test_capture");

/// `FactExpr::Read` wire tag.
pub(crate) const TAG_EXPR_READ: WireTag<'static> = WireTag("expr_read");
/// `FactExpr::Read` syntax-property shorthand wire tag.
pub(crate) const TAG_EXPR_FACT: WireTag<'static> = WireTag("expr_fact");
/// `FactExpr::Text` wire tag.
pub(crate) const TAG_EXPR_TEXT: WireTag<'static> = WireTag("expr_text");
/// `FactExpr::TextSet` wire tag.
pub(crate) const TAG_EXPR_TEXT_SET: WireTag<'static> = WireTag("expr_text_set");
/// `FactExpr::Number` wire tag.
pub(crate) const TAG_EXPR_NUM: WireTag<'static> = WireTag("expr_num");
/// `FactExpr::Tuple` wire tag.
pub(crate) const TAG_EXPR_TUPLE: WireTag<'static> = WireTag("expr_tuple");
/// `FactExpr::TupleSet` wire tag.
pub(crate) const TAG_EXPR_TUPLE_SET: WireTag<'static> = WireTag("expr_tuple_set");
/// `FactExpr::Between` wire tag.
pub(crate) const TAG_EXPR_BETWEEN: WireTag<'static> = WireTag("expr_between");
/// `FactExpr::LeadingGap` wire tag.
pub(crate) const TAG_EXPR_LEADING_GAP: WireTag<'static> = WireTag("expr_leading_gap");
/// `FactExpr::TrailingGap` wire tag.
pub(crate) const TAG_EXPR_TRAILING_GAP: WireTag<'static> = WireTag("expr_trailing_gap");
/// `FactExpr::StripPrefix` wire tag.
pub(crate) const TAG_EXPR_STRIP_PREFIX: WireTag<'static> = WireTag("expr_strip_prefix");
/// `FactExpr::StripSuffix` wire tag.
pub(crate) const TAG_EXPR_STRIP_SUFFIX: WireTag<'static> = WireTag("expr_strip_suffix");
/// `FactExpr::Concat` wire tag.
pub(crate) const TAG_EXPR_CONCAT: WireTag<'static> = WireTag("expr_concat");
/// `FactExpr::Lower` wire tag.
pub(crate) const TAG_EXPR_LOWER: WireTag<'static> = WireTag("expr_lower");
/// `FactExpr::NaturalKey` wire tag.
pub(crate) const TAG_EXPR_NATURAL_KEY: WireTag<'static> = WireTag("expr_natural_key");
/// `FactExpr::CharLen` wire tag.
pub(crate) const TAG_EXPR_CHAR_LEN: WireTag<'static> = WireTag("expr_char_len");
/// `FactExpr::CountMatches` wire tag.
pub(crate) const TAG_EXPR_COUNT_MATCHES: WireTag<'static> = WireTag("expr_count_matches");
/// `FactExpr::DistinctMatches` wire tag.
pub(crate) const TAG_EXPR_DISTINCT_MATCHES: WireTag<'static> = WireTag("expr_distinct_matches");
/// `FactExpr::AncestorCount` wire tag.
pub(crate) const TAG_EXPR_ANCESTOR_COUNT: WireTag<'static> = WireTag("expr_ancestor_count");
/// `FactExpr::ChildCount` wire tag.
pub(crate) const TAG_EXPR_CHILD_COUNT: WireTag<'static> = WireTag("expr_child_count");
/// `FactExpr::Maximum` wire tag.
pub(crate) const TAG_EXPR_MAXIMUM: WireTag<'static> = WireTag("expr_maximum");
/// `FactExpr::DistinctCount` wire tag.
pub(crate) const TAG_EXPR_DISTINCT_COUNT: WireTag<'static> = WireTag("expr_distinct_count");
/// `FactExpr::FirstInFile` wire tag.
pub(crate) const TAG_EXPR_FIRST_IN_FILE: WireTag<'static> = WireTag("expr_first_in_file");
/// `FactExpr::PrevInFile` wire tag.
pub(crate) const TAG_EXPR_PREV_IN_FILE: WireTag<'static> = WireTag("expr_prev_in_file");
/// `FactExpr::PriorCountInFile` wire tag.
pub(crate) const TAG_EXPR_PRIOR_COUNT_IN_FILE: WireTag<'static> =
    WireTag("expr_prior_count_in_file");
/// `FactExpr::CountInFile` wire tag.
pub(crate) const TAG_EXPR_COUNT_IN_FILE: WireTag<'static> = WireTag("expr_count_in_file");
/// `FactExpr::Add` wire tag.
pub(crate) const TAG_EXPR_ADD: WireTag<'static> = WireTag("expr_add");
/// `FactExpr::Subtract` wire tag.
pub(crate) const TAG_EXPR_SUB: WireTag<'static> = WireTag("expr_sub");
/// `PathQuerySpec::Void` wire tag.
pub(crate) const TAG_EXPR_PATH_VOID: WireTag<'static> = WireTag("expr_path_void");
/// `PathQuerySpec::Before` wire tag.
pub(crate) const TAG_EXPR_PATH_BEFORE: WireTag<'static> = WireTag("expr_path_before");
/// `PathQuerySpec::Count` wire tag.
pub(crate) const TAG_EXPR_PATH_COUNT: WireTag<'static> = WireTag("expr_path_count");
/// `FlowStepOperator` wire tag.
pub(crate) const TAG_FLOW_STEP_OP: WireTag<'static> = WireTag("flow_step_op");
/// `FlowSelectorSpec` wire tag.
pub(crate) const TAG_FLOW_SELECTOR: WireTag<'static> = WireTag("flow_selector");
/// `FactSeries::Start` wire tag.
pub(crate) const TAG_SERIES_START: WireTag<'static> = WireTag("series_start");
/// `FactSeries::Column` wire tag.
pub(crate) const TAG_SERIES_COL: WireTag<'static> = WireTag("series_col");
/// `FactSeries::Difference` wire tag.
pub(crate) const TAG_SERIES_DIFF: WireTag<'static> = WireTag("series_diff");
/// `FactSeries::PriorMax` wire tag.
pub(crate) const TAG_SERIES_PRIOR_MAX: WireTag<'static> = WireTag("series_prior_max");
/// `FactSeries::Value` wire tag.
pub(crate) const TAG_SERIES_VALUE: WireTag<'static> = WireTag("series_value");
/// `FactCondition` wire tag.
pub(crate) const TAG_COND: WireTag<'static> = WireTag("cond");
/// `FactDisjunction` wire tag.
pub(crate) const TAG_OR_GROUP: WireTag<'static> = WireTag("or_group");

/// `QueryClause` wire tag.
pub(crate) const TAG_CLAUSE: WireTag<'static> = WireTag("clause");
/// `EmitBound::Start` wire tag.
pub(crate) const TAG_BOUND_START: WireTag<'static> = WireTag("bound_start");
/// `EmitBound::End` wire tag.
pub(crate) const TAG_BOUND_END: WireTag<'static> = WireTag("bound_end");
/// `EmitBound::LineStart` wire tag.
pub(crate) const TAG_BOUND_LINE_START: WireTag<'static> = WireTag("bound_line_start");
/// `EmitBound::NextLine` wire tag.
pub(crate) const TAG_BOUND_NEXT_LINE: WireTag<'static> = WireTag("bound_next_line");
/// `EmitExtent::Span` wire tag.
pub(crate) const TAG_EXTENT_SPAN: WireTag<'static> = WireTag("extent_span");
/// `EmitExtent::Keyed` wire tag.
pub(crate) const TAG_EXTENT_KEYED: WireTag<'static> = WireTag("extent_keyed");
/// `EmitExtent::Bounds` wire tag.
pub(crate) const TAG_EXTENT_BOUNDS: WireTag<'static> = WireTag("extent_bounds");
/// `SuppressionScope::Binding` wire tag.
pub(crate) const TAG_SUPPRESS_BINDING: WireTag<'static> = WireTag("suppress_binding");
/// `SuppressionPolicy::Scoped` wire tag.
pub(crate) const TAG_SUPPRESS_SCOPED: WireTag<'static> = WireTag("suppress_scoped");
/// `SuppressionPolicy::Comments` wire tag.
pub(crate) const TAG_SUPPRESS_COMMENTS: WireTag<'static> = WireTag("suppress_comments");
/// `SuppressionPolicy::AuditComments` wire tag.
pub(crate) const TAG_AUDIT_COMMENTS: WireTag<'static> = WireTag("audit_comments");
/// `RuleArm::Emit` wire tag.
pub(crate) const TAG_ARM_EMIT: WireTag<'static> = WireTag("arm_emit");
/// `RuleArm::Exclude` wire tag.
pub(crate) const TAG_ARM_EXCLUDE: WireTag<'static> = WireTag("arm_exclude");
/// `RuleArm::ExcludeKeyed` wire tag.
pub(crate) const TAG_ARM_EXCLUDE_KEYED: WireTag<'static> = WireTag("arm_exclude_keyed");
/// `RuleArm::ExcludeSpan` wire tag.
pub(crate) const TAG_ARM_EXCLUDE_SPAN: WireTag<'static> = WireTag("arm_exclude_span");
/// `QuerySpec` wire tag.
pub(crate) const TAG_QUERY: WireTag<'static> = WireTag("query");
/// `ExtractCellExpr::Scalar` column wire tag.
pub(crate) const TAG_COL_SCALAR: WireTag<'static> = WireTag("col_scalar");
/// `ExtractCellExpr::SlotSpan` column wire tag.
pub(crate) const TAG_COL_SPAN: WireTag<'static> = WireTag("col_span");
/// `ExtractCellExpr::HullSpan` column wire tag.
pub(crate) const TAG_COL_HULL: WireTag<'static> = WireTag("col_hull");
/// `ExtractClauseSpec` wire tag.
pub(crate) const TAG_EXTRACT: WireTag<'static> = WireTag("extract");
/// `CompareBindingSpec` wire tag.
pub(crate) const TAG_CMP_BINDING: WireTag<'static> = WireTag("cmp_binding");
/// `CompareValueExpr::Column` wire tag.
pub(crate) const TAG_CMP_COL: WireTag<'static> = WireTag("cmp_col");
/// `CompareValueExpr::Text` wire tag.
pub(crate) const TAG_CMP_TEXT: WireTag<'static> = WireTag("cmp_text");
/// `CompareValueExpr::Number` wire tag.
pub(crate) const TAG_CMP_NUM: WireTag<'static> = WireTag("cmp_num");
/// `CompareValueExpr::TextSet` wire tag.
pub(crate) const TAG_CMP_TEXT_SET: WireTag<'static> = WireTag("cmp_text_set");
/// `CompareValueExpr::NumberSet` wire tag.
pub(crate) const TAG_CMP_NUM_SET: WireTag<'static> = WireTag("cmp_num_set");
/// `CompareValueExpr::Tuple` wire tag.
pub(crate) const TAG_CMP_TUPLE: WireTag<'static> = WireTag("cmp_tuple");
/// `CompareValueExpr::TupleSet` wire tag.
pub(crate) const TAG_CMP_TUPLE_SET: WireTag<'static> = WireTag("cmp_tuple_set");
/// `CompareValueExpr::Concat` wire tag.
pub(crate) const TAG_CMP_CONCAT: WireTag<'static> = WireTag("cmp_concat");
/// `CompareValueExpr::Capture` wire tag.
pub(crate) const TAG_CMP_CAPTURE: WireTag<'static> = WireTag("cmp_capture");
/// `CompareValueExpr::Lower` wire tag.
pub(crate) const TAG_CMP_LOWER: WireTag<'static> = WireTag("cmp_lower");
/// `CompareValueExpr::StripPrefix` wire tag.
pub(crate) const TAG_CMP_STRIP_PREFIX: WireTag<'static> = WireTag("cmp_strip_prefix");
/// `CompareValueExpr::StripSuffix` wire tag.
pub(crate) const TAG_CMP_STRIP_SUFFIX: WireTag<'static> = WireTag("cmp_strip_suffix");
/// `CompareValueExpr::CharLen` wire tag.
pub(crate) const TAG_CMP_CHAR_LEN: WireTag<'static> = WireTag("cmp_char_len");
/// `CompareValueExpr::NaturalKey` wire tag.
pub(crate) const TAG_CMP_NATURAL_KEY: WireTag<'static> = WireTag("cmp_natural_key");
/// `CompareValueExpr::Add` wire tag.
pub(crate) const TAG_CMP_ADD: WireTag<'static> = WireTag("cmp_add");
/// `CompareValueExpr::Subtract` wire tag.
pub(crate) const TAG_CMP_SUB: WireTag<'static> = WireTag("cmp_sub");
/// `ComparePredSpec::True` wire tag.
pub(crate) const TAG_CMP_TRUE: WireTag<'static> = WireTag("cmp_true");
/// `ComparePredSpec::And` wire tag.
pub(crate) const TAG_CMP_AND: WireTag<'static> = WireTag("cmp_and");
/// `ComparePredSpec::Or` wire tag.
pub(crate) const TAG_CMP_OR: WireTag<'static> = WireTag("cmp_or");
/// `ComparePredSpec::Compare` wire tag.
pub(crate) const TAG_CMP_COND: WireTag<'static> = WireTag("cmp_cond");
/// `ComparePredSpec::Exists` wire tag.
pub(crate) const TAG_CMP_EXISTS: WireTag<'static> = WireTag("cmp_exists");
/// `ComparePredSpec::NotExists` wire tag.
pub(crate) const TAG_CMP_NOT_EXISTS: WireTag<'static> = WireTag("cmp_not_exists");
/// `ComparePredSpec::Count` wire tag.
pub(crate) const TAG_CMP_COUNT: WireTag<'static> = WireTag("cmp_count");
/// `ComparePredSpec::Cyclic` wire tag.
pub(crate) const TAG_CMP_CYCLIC: WireTag<'static> = WireTag("cmp_cyclic");
/// `CompareEmitFieldSpec` wire tag.
pub(crate) const TAG_CMP_FIELD: WireTag<'static> = WireTag("cmp_field");
/// `CompareClauseSpec` wire tag.
pub(crate) const TAG_COMPARE: WireTag<'static> = WireTag("compare");
/// `MultiQuerySpec` wire tag.
pub(crate) const TAG_MULTI_QUERY: WireTag<'static> = WireTag("multi_query");

// --- Closed spellings ---
/// `EdgeSeal::Exists` spelling.
pub(crate) const SPELL_EXISTS: &str = "exists";
/// `EdgeSeal::Absent` spelling.
pub(crate) const SPELL_ABSENT: &str = "absent";
/// `EdgeSeal::First` and `EmitExtent::First` spelling.
pub(crate) const SPELL_FIRST: &str = "first";
/// `EdgeSeal::Last` spelling.
pub(crate) const SPELL_LAST: &str = "last";
/// `EmitExtent::Primary` spelling.
pub(crate) const SPELL_PRIMARY: &str = "primary";
/// `EmitExtent::Line` spelling.
pub(crate) const SPELL_LINE: &str = "line";
/// `SuppressionScope::Finding` spelling.
pub(crate) const SPELL_FINDING: &str = "finding";
/// `FlowSelection::All` spelling.
pub(crate) const SPELL_ALL: &str = "all";
/// `ContextAxis::Field` spelling.
pub(crate) const AXIS_FIELD: &str = "field";
/// `ContextAxis::Child` spelling.
pub(crate) const AXIS_CHILD: &str = "child";
/// `ContextAxis::Contains` spelling.
pub(crate) const AXIS_CONTAINS: &str = "contains";
/// `ContextAxis::Parent` spelling.
pub(crate) const AXIS_PARENT: &str = "parent";
/// `ContextAxis::Nearest` spelling.
pub(crate) const AXIS_NEAREST: &str = "nearest";
/// `ContextAxis::Ancestor` spelling.
pub(crate) const AXIS_ANCESTOR: &str = "ancestor";
/// `ContextAxis::After` spelling.
pub(crate) const AXIS_AFTER: &str = "after";
/// `ContextAxis::Before` spelling.
pub(crate) const AXIS_BEFORE: &str = "before";
/// `ContextAxis::Prev` spelling.
pub(crate) const AXIS_PREV: &str = "prev";
/// `ContextAxis::Next` spelling.
pub(crate) const AXIS_NEXT: &str = "next";
/// `ContextAxis::Prior` spelling.
pub(crate) const AXIS_PRIOR: &str = "prior";
/// `ContextAxis::Leading` spelling.
pub(crate) const AXIS_LEADING: &str = "leading";
/// `ContextAxis::Declaration` spelling.
pub(crate) const AXIS_DECLARATION: &str = "declaration";
/// `ContextAxis::Shadowed` spelling.
pub(crate) const AXIS_SHADOWED: &str = "shadowed";

// --- Diagnostic context labels ---
/// Context label for `file_filter`.
pub(crate) const CTX_FILE_FILTER: ContextLabel = ContextLabel("file_filter");
/// Context label for `fact inline test`.
pub(crate) const CTX_FACT_INLINE: ContextLabel = ContextLabel("fact inline test");
/// Context label for `node test`.
pub(crate) const CTX_NODE_TEST: ContextLabel = ContextLabel("node test");
/// Context label for `node tests`.
pub(crate) const CTX_NODE_TESTS: ContextLabel = ContextLabel("node tests");
/// Context label for `lexical test`.
pub(crate) const CTX_LEXICAL_TEST: ContextLabel = ContextLabel("lexical test");
/// Context label for `lexical tests`.
pub(crate) const CTX_LEXICAL_TESTS: ContextLabel = ContextLabel("lexical tests");
/// Context label for `file test`.
pub(crate) const CTX_FILE_TEST: ContextLabel = ContextLabel("file test");
/// Context label for `file tests`.
pub(crate) const CTX_FILE_TESTS: ContextLabel = ContextLabel("file tests");
/// Context label for `wrapper_branch`.
pub(crate) const CTX_WRAPPER_BRANCH: ContextLabel = ContextLabel("wrapper_branch");
/// Context label for `through`.
pub(crate) const CTX_THROUGH: ContextLabel = ContextLabel("through");
/// Context label for `through_any`.
pub(crate) const CTX_THROUGH_ANY: ContextLabel = ContextLabel("through_any");
/// Context label for `outside`.
pub(crate) const CTX_OUTSIDE: ContextLabel = ContextLabel("outside");
/// Context label for `key_by`.
pub(crate) const CTX_KEY_BY: ContextLabel = ContextLabel("key_by");
/// Context label for `flow_step_op`.
pub(crate) const CTX_FLOW_STEP_OP: ContextLabel = ContextLabel("flow_step_op");
/// Context label for `flow_selector`.
pub(crate) const CTX_FLOW_SELECTOR: ContextLabel = ContextLabel("flow_selector");
/// Context label for `emit bound`.
pub(crate) const CTX_EMIT_BOUND: ContextLabel = ContextLabel("emit bound");
/// Context label for `emit extent`.
pub(crate) const CTX_EMIT_EXTENT: ContextLabel = ContextLabel("emit extent");
/// Context label for `suppression`.
pub(crate) const CTX_SUPPRESSION: ContextLabel = ContextLabel("suppression");
/// Context label for `suppression scope`.
pub(crate) const CTX_SUPPRESSION_SCOPE: ContextLabel = ContextLabel("suppression scope");
/// Context label for `edge seal`.
pub(crate) const CTX_EDGE_SEAL: ContextLabel = ContextLabel("edge seal");
/// Context label for `edge axis`.
pub(crate) const CTX_EDGE_AXIS: ContextLabel = ContextLabel("edge axis");
/// Context label for `line scope`.
pub(crate) const CTX_LINE_SCOPE: ContextLabel = ContextLabel("line scope");
/// Context label for `flow selection`.
pub(crate) const CTX_FLOW_SELECTION: ContextLabel = ContextLabel("flow selection");
/// Context label for `fact expression`.
pub(crate) const CTX_FACT_EXPR: ContextLabel = ContextLabel("fact expression");
/// Context label for `fact series`.
pub(crate) const CTX_FACT_SERIES: ContextLabel = ContextLabel("fact series");
/// Context label for `cond`.
pub(crate) const CTX_COND: ContextLabel = ContextLabel("cond");
/// Context label for `where`.
pub(crate) const CTX_WHERE: ContextLabel = ContextLabel("where");
/// Context label for `or_group`.
pub(crate) const CTX_OR_GROUP: ContextLabel = ContextLabel("or_group");
/// Context label for `or_groups`.
pub(crate) const CTX_OR_GROUPS: ContextLabel = ContextLabel("or_groups");
/// Context label for `shape`.
pub(crate) const CTX_SHAPE: ContextLabel = ContextLabel("shape");
/// Context label for `edge`.
pub(crate) const CTX_EDGE: ContextLabel = ContextLabel("edge");
/// Context label for `line_edge`.
pub(crate) const CTX_LINE_EDGE: ContextLabel = ContextLabel("line_edge");
/// Context label for `compare value`.
pub(crate) const CTX_CMP_VALUE: ContextLabel = ContextLabel("compare value");
/// Context label for `binding`.
pub(crate) const CTX_CMP_BINDING: ContextLabel = ContextLabel("binding");
/// Context label for `compare predicate`.
pub(crate) const CTX_CMP_PRED: ContextLabel = ContextLabel("compare predicate");
/// Context label for `compare field`.
pub(crate) const CTX_CMP_FIELD: ContextLabel = ContextLabel("compare field");
/// Context label for `compare`.
pub(crate) const CTX_COMPARE: ContextLabel = ContextLabel("compare");
/// Context label for `clause`.
pub(crate) const CTX_CLAUSE: ContextLabel = ContextLabel("clause");
/// Context label for `rule arm`.
pub(crate) const CTX_RULE_ARM: ContextLabel = ContextLabel("rule arm");
/// Context label for `QUERY`.
pub(crate) const CTX_QUERY: ContextLabel = ContextLabel("QUERY");
/// Context label for `extract column`.
pub(crate) const CTX_EXTRACT_COL: ContextLabel = ContextLabel("extract column");
/// Context label for `extract`.
pub(crate) const CTX_EXTRACT: ContextLabel = ContextLabel("extract");
/// Context label for `MULTI_QUERY`.
pub(crate) const CTX_MULTI_QUERY: ContextLabel = ContextLabel("MULTI_QUERY");

// --- Static error detail strings ---
/// Detail when an edge sets more than one path modifier.
pub(crate) const ERR_CONFLICTING_EDGE_PATH: &str =
    "edge may specify at most one of through, through_any, or outside";
/// Detail when a `line_edge` targets a non-line anchor.
pub(crate) const ERR_LINE_EDGE_TARGET: &str = "line_edge target must be a line_anchor";
/// Detail when a compare field tuple/list is not length 2.
pub(crate) const ERR_CMP_FIELD_PAIR: &str =
    "compare field must be cmp_field(name, expr) or a 2-element pair";
/// Detail when an iterative decode stack underflows or leaves extra values.
pub(crate) const ERR_STACK_IMBALANCE: &str = "malformed Starlark expression stack";
/// Detail when a library index is out of bounds during planning.
pub(crate) const ERR_LIBRARY_INDEX: &str = "library index out of bounds";
/// Detail when a planned library slot is missing or already consumed.
pub(crate) const ERR_LIBRARY_SLOT: &str = "missing planned library slot";
/// Detail when an entry module omits `QUERY`.
pub(crate) const ERR_MISSING_QUERY: &str = "missing top-level `QUERY` export";
/// Detail when a multi-query entry module omits both `MULTI_QUERY` and `QUERY`.
pub(crate) const ERR_MISSING_MULTI: &str = "missing top-level `MULTI_QUERY` or `QUERY` export";
