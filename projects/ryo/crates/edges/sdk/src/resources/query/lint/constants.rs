//! Lint dispatch measurements and static catalog documentation tables.

use crate::domain::catalog::types::{
    CatalogFieldSpec, CatalogOperatorSpec, StaticCatalogText as Text,
};
use ryo_operators::operator_catalog::types::OperatorName;

/// Point name emitted around `Linter` construction.
pub(super) const POINT_LINTER_NEW: &[u8] = b"sdk.linter.new";

/// Point name emitted around non-empty `Linter::lint` rounds.
pub(super) const POINT_LINTER_LINT: &[u8] = b"sdk.linter.lint";

/// Count name for input request counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Count name for output answer counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Coverage label when neither provider can answer a relation.
pub(crate) const UNAVAILABLE: &str = "unavailable";

/// Static documentation table for every query operator.
pub(crate) const OPERATOR_SPECS: &[CatalogOperatorSpec] = &[
    CatalogOperatorSpec {
        operator: OperatorName::SpanBetween,
        name: Text("span-between"),
        summary: Text(
            "Append [start.start, end.end) in the current file, preserving every input row. Absent spans propagate; invalid byte ranges fail.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Per-file input rows.")),
            CatalogFieldSpec::required(
                Text("start"),
                Text("Span column supplying the start offset."),
            ),
            CatalogFieldSpec::required(Text("end"), Text("Span column supplying the end offset.")),
            CatalogFieldSpec::required(Text("output"), Text("New span column.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = span-between(from="function", start="span", end="span", output="diagnostic_span"); emit example subject file key(diagnostic_span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::SpanBounds,
        name: Text("span-bounds"),
        summary: Text(
            "Append zero-based start and exclusive end byte offsets of each present ordered span. Input order and duplicates are preserved; absent, reversed, or out-of-file spans fail before their row emits.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input rows.")),
            CatalogFieldSpec::required(Text("span"), Text("Physical span column to inspect.")),
            CatalogFieldSpec::joined(
                Text("start"),
                Text("output"),
                Text("New zero-based start byte column."),
            ),
            CatalogFieldSpec::joined(
                Text("end"),
                Text("output"),
                Text("New exclusive end byte column."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = span-bounds(from="function", span="span", start-output="begin", end-output="finish"); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::SourceMatches,
        name: Text("source-matches"),
        summary: Text(
            "For each per-file input row, append one absolute physical span for each non-overlapping regex occurrence in its checked source span. Input order and duplicates are preserved; zero-width matches use the regex engine's ordered match positions. Absent spans emit no rows; invalid ranges fail before that row emits.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Per-file input rows.")),
            CatalogFieldSpec::required(
                Text("span"),
                Text("Physical source span column to search."),
            ),
            CatalogFieldSpec::required(Text("pattern"), Text("Literal regular expression.")),
            CatalogFieldSpec::required(
                Text("output"),
                Text("New absolute occurrence span column."),
            ),
            CatalogFieldSpec::optional(
                Text("base-line"),
                Text(
                    "Optional positive one-based line at the input span's start; requires line-output.",
                ),
            ),
            CatalogFieldSpec::optional(
                Text("line-output"),
                Text("Optional output line at each match start; requires base-line."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = source-matches(from="syntax-tree", span="span", pattern="TODO", output="match_span"); emit example subject file key(match_span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::RenderSyntax,
        name: Text("render-syntax"),
        summary: Text(
            "Append exact provider-rendered syntax for an already selected node in a declared embedding context. Unsupported valid syntax makes the consuming rule incomplete.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Candidate rows from this file.")),
            CatalogFieldSpec::required(Text("node"), Text("Node column to render.")),
            CatalogFieldSpec::required(
                Text("context"),
                Text(
                    "Embedding role: assignment-target, attribute-receiver, or positional-argument.",
                ),
            ),
            CatalogFieldSpec::required(Text("output"), Text("New exact text column.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = render-syntax(from="syntax-tree", node="id", context="assignment-target", output="rendered"); emit example subject file key(id);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::FitsRendered,
        name: Text("fits-rendered"),
        summary: Text(
            "Keep rendered candidates whose physical display lines fit a declared maximum, including the original source prefix on the first line and tab stops.",
        ),
        fields: &[
            CatalogFieldSpec::required(
                Text("from"),
                Text("Rendered candidate rows from this file."),
            ),
            CatalogFieldSpec::required(Text("texts"), Text("Ordered exact rendered text columns.")),
            CatalogFieldSpec::required(
                Text("literals"),
                Text("Literal separators, one more than the text columns."),
            ),
            CatalogFieldSpec::required(Text("span"), Text("Original physical statement span.")),
            CatalogFieldSpec::joined(Text("max"), Text("line"), Text("Maximum display columns.")),
            CatalogFieldSpec::joined(Text("tab"), Text("width"), Text("Physical tab stop width.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = fits-rendered(from="function", texts=["name"], literals=["", ""], span="span", max-line=88, tab-width=8); emit example subject file key(id);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Replace,
        name: Text("replace"),
        summary: Text("Append text with literal replacement of regex matches."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input rows.")),
            CatalogFieldSpec::required(Text("text"), Text("Text column.")),
            CatalogFieldSpec::required(Text("pattern"), Text("Constant regular expression.")),
            CatalogFieldSpec::required(Text("replacement"), Text("Literal replacement text.")),
            CatalogFieldSpec::required(Text("output"), Text("New output column.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = replace(from="function", text="name", pattern="_", replacement="-", output="label"); emit example subject file key(label);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::OrderedMatch,
        name: Text("ordered-match"),
        summary: Text(
            "Consume the earliest later right row for each ordered left row in an equal-key group.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Left input.")),
            CatalogFieldSpec::required(Text("right"), Text("Right input.")),
            CatalogFieldSpec::joined(Text("left"), Text("on"), Text("Left equality keys.")),
            CatalogFieldSpec::joined(Text("right"), Text("on"), Text("Right equality keys.")),
            CatalogFieldSpec::joined(Text("left"), Text("order"), Text("Left numeric order.")),
            CatalogFieldSpec::joined(Text("right"), Text("order"), Text("Right numeric order.")),
            CatalogFieldSpec::required(
                Text("output"),
                Text("Named columns with explicit input sources."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let requests = extend(from="function", values={sequence: 1}); let replies = extend(from="function", values={sequence: 2}); let example = ordered-match(left=requests, right=replies, left-on=[file,name], right-on=[file,name], left-order="sequence", right-order="sequence", output={file: [left,file], name: [right,name]}); emit example subject file key(name);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::OrderedDfs,
        name: Text("ordered-dfs"),
        summary: Text(
            "Visit outgoing edges in numeric order, recursively depth first for each distinct partition/root.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Root rows.")),
            CatalogFieldSpec::required(Text("root"), Text("Root entity column.")),
            CatalogFieldSpec::required(Text("edges"), Text("Directed edge rows.")),
            CatalogFieldSpec::required(Text("source"), Text("Edge source column.")),
            CatalogFieldSpec::required(Text("destination"), Text("Edge destination column.")),
            CatalogFieldSpec::required(
                Text("order"),
                Text("Numeric outgoing-edge order; ties are rejected."),
            ),
            CatalogFieldSpec::required(
                Text("edge"),
                Text("Edge identity column retained on every visit."),
            ),
            CatalogFieldSpec::optional(
                Text("keys"),
                Text(
                    "Matching partition columns of roots and edges, in output order; omitted means one graph.",
                ),
            ),
            CatalogFieldSpec::required(
                Text("output"),
                Text("Name of the zero-based visit ordinal column."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let roots = select id as root, file from "function"; let edges = select parent as source, child as destination, ordinal as position, child as base, file from "syntax-child"; let example = ordered-dfs(from=roots,root=root,edges=edges,source=source,destination=destination,order=position,edge=base,keys=[file],output=visit); emit example subject file key(base,visit);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Worklist,
        name: Text("worklist"),
        summary: Text(
            "Run a first-in-first-out worklist over a graph from each distinct partition/root: an entity leaving the queue follows its edges whose before-state is the state it holds then, in numeric order, each joining its after-state into the destination by the lattice's least upper bound; a destination whose state changes joins the queue again. One row for each edge followed, with the destination's state after the join; every entity starts at the lattice's least state.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Root rows.")),
            CatalogFieldSpec::required(Text("root"), Text("Root entity column.")),
            CatalogFieldSpec::required(Text("state"), Text("The root's starting state column.")),
            CatalogFieldSpec::required(
                Text("edges"),
                Text("Directed edge rows, one for each before-state an edge is followed in."),
            ),
            CatalogFieldSpec::required(Text("source"), Text("Edge source column.")),
            CatalogFieldSpec::required(Text("destination"), Text("Edge destination column.")),
            CatalogFieldSpec::required(
                Text("order"),
                Text(
                    "Numeric outgoing-edge order; ties within a source and before-state are rejected.",
                ),
            ),
            CatalogFieldSpec::required(
                Text("before"),
                Text("The state the source must hold for the edge to be followed."),
            ),
            CatalogFieldSpec::required(
                Text("after"),
                Text("The state the edge joins into its destination."),
            ),
            CatalogFieldSpec::required(
                Text("lattice"),
                Text(
                    "Lattice rows: a lower state and a state above it. The states must form a lattice.",
                ),
            ),
            CatalogFieldSpec::required(Text("lower"), Text("The lower state column.")),
            CatalogFieldSpec::required(Text("upper"), Text("The upper state column.")),
            CatalogFieldSpec::optional(
                Text("keys"),
                Text(
                    "Matching partition columns of roots and edges, in output order; omitted means one graph.",
                ),
            ),
            CatalogFieldSpec::required(
                Text("output"),
                Text("Name of the column holding the destination's state after the edge."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let starts = select id as root, file from "function"; let roots = extend(from=starts,values={state:0}); let raw = select id as source, id as destination, file from "function"; let edges = extend(from=raw,values={position:0,before:0,after:1}); let files = select file from "function"; let lattice = extend(from=files,values={lower:0,upper:1}); let example = worklist(from=roots,root=root,state=state,edges=edges,source=source,destination=destination,order=position,before=before,after=after,lattice=lattice,lower=lower,upper=upper,keys=[file],output=reached); emit example subject root key(before,reached);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Select,
        name: Text("select"),
        summary: Text("Keep rows for which every comparison is true."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input to filter.")),
            CatalogFieldSpec::optional(
                Text("where"),
                Text("Typed comparisons of columns, literals, parameters or functions of them."),
            ),
        ],
        notes: &[
            Text("comparison family: equality"),
            Text("comparison family: ordering"),
            Text("comparison family: float-text"),
            Text(
                "comparison family: numeric, numeric_gte(value, 86400) compares canonical integer/binary64 text or integer cells without rounding integers; NaN and malformed text are false",
            ),
            Text(
                "integer_successor(left, right): true only when right is exactly left plus one; canonical integer text or integer cells, no float coercion",
            ),
            Text("comparison family: membership"),
            Text("comparison family: glob"),
            Text(
                "comparison family: affix, starts_with(path, \"src/\") or ends_with(name, \"Service\"), each side text",
            ),
            Text(
                "function: concat(a, b, ...) joins two or more texts, concat(pascal(p.pkg), \"Service\") is TodoListsService for todo_lists",
            ),
            Text("function: pascal(text) writes todo_lists as TodoLists"),
            Text("function: camel(text) writes todo_lists as todoLists"),
            Text("function: snake(text) writes TodoLists as todo_lists"),
            Text("function: kebab(text) writes TodoLists as todo-lists"),
        ],
        example: Text(
            r#"let example = select * from "function" where name = "example"; emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Project,
        name: Text("project"),
        summary: Text("Keep named columns and deduplicate equal rows."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input to project.")),
            CatalogFieldSpec::required(Text("columns"), Text("Columns retained in output.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = select file, name from "function"; emit example subject file key(name);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Extend,
        name: Text("extend"),
        summary: Text("Append numeric or flag columns."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input to extend.")),
            CatalogFieldSpec::required(
                Text("values"),
                Text("New columns from numbers or parameters."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = extend(from="function", values={layer: 1}); emit example subject file key(layer);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Join,
        name: Text("join"),
        summary: Text("Combine rows with equal typed keys."),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Left input.")),
            CatalogFieldSpec::required(Text("right"), Text("Right input.")),
            CatalogFieldSpec::joined(
                Text("left"),
                Text("on"),
                Text("Left equality keys; empty for Cartesian product."),
            ),
            CatalogFieldSpec::joined(Text("right"), Text("on"), Text("Right equality keys.")),
            CatalogFieldSpec::required(
                Text("output"),
                Text("Output names and their explicit input sources."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = select l.file, r.name from "function" as l join "function" as r on l.file = r.file; emit example subject file key(name);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Union,
        name: Text("union"),
        summary: Text("Rows present in either same-schema input."),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Left input.")),
            CatalogFieldSpec::required(Text("right"), Text("Right input.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = union(left="function", right="function"); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Intersection,
        name: Text("intersection"),
        summary: Text("Rows present in both same-schema inputs."),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Left input.")),
            CatalogFieldSpec::required(Text("right"), Text("Right input.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = intersection(left="function", right="function"); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Difference,
        name: Text("difference"),
        summary: Text("Left rows absent from a complete same-schema right input."),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Rows to retain.")),
            CatalogFieldSpec::required(Text("right"), Text("Rows to subtract.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = difference(left="function", right="function"); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Antijoin,
        name: Text("antijoin"),
        summary: Text("Left rows without a complete matching right key."),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Rows to retain when unmatched.")),
            CatalogFieldSpec::required(Text("right"), Text("Rows consulted for matches.")),
            CatalogFieldSpec::joined(Text("left"), Text("on"), Text("Nonempty left match keys.")),
            CatalogFieldSpec::joined(
                Text("right"),
                Text("on"),
                Text("Nonempty right match keys."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = antijoin(left="function", right="function", left-on=[file], right-on=[file]); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::AsOf,
        name: Text("as-of"),
        summary: Text(
            "Match each left row with the nearest right row in its key group according to the requested order bound.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("left"), Text("Left rows each answered once.")),
            CatalogFieldSpec::required(Text("right"), Text("Right rows searched.")),
            CatalogFieldSpec::joined(Text("left"), Text("on"), Text("Left equality keys.")),
            CatalogFieldSpec::joined(Text("right"), Text("on"), Text("Right equality keys.")),
            CatalogFieldSpec::joined(Text("left"), Text("order"), Text("Left order column.")),
            CatalogFieldSpec::joined(Text("right"), Text("order"), Text("Right order column.")),
            CatalogFieldSpec::required(Text("bound"), Text("Which right row is nearest.")),
            CatalogFieldSpec::required(
                Text("output"),
                Text("Output columns from left and right inputs."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let left = extend(from="function", values={seq: 2}); let right = extend(from="function", values={seq: 1}); let example = as-of(left=left, right=right, left-on=[file], right-on=[file], left-order=seq, right-order=seq, bound=at-most, output={file: [left,file], name: [right,name]}); emit example subject file key(name);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::GroupCount,
        name: Text("group-count"),
        summary: Text("Group rows and append a count."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows to aggregate.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying one group.")),
            CatalogFieldSpec::optional(
                Text("distinct"),
                Text("Count distinct values of this column."),
            ),
            CatalogFieldSpec::required(Text("count"), Text("Output count column.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = group-count(from="function", keys=[file], distinct=name, count=functions); emit example subject file key(functions);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::GroupDigest,
        name: Text("group-digest"),
        summary: Text(
            "Group rows and append a digest of the set of distinct values of a column, and how many there are.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows to aggregate.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying one group.")),
            CatalogFieldSpec::required(
                Text("distinct"),
                Text("The column whose distinct values are digested."),
            ),
            CatalogFieldSpec::required(
                Text("digest"),
                Text(
                    "Output digest column: equal sets give equal digests, whatever the order or repeats.",
                ),
            ),
            CatalogFieldSpec::required(
                Text("count"),
                Text("Output column holding how many distinct values the group has."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = group-digest(from="function", keys=[file], distinct=name, digest=names, count=how-many); emit example subject file key(names);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::GroupMin,
        name: Text("group-min"),
        summary: Text(
            "Keep one row per key group: the row with the minimum value in the order column.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows to group.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying one group.")),
            CatalogFieldSpec::required(
                Text("order"),
                Text("Order column minimized within each group."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let rows = extend(from="function", values={pos: 1}); let example = group-min(from=rows, keys=[file], order=pos); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::GroupMax,
        name: Text("group-max"),
        summary: Text(
            "Keep one row per key group: the row with the maximum value in the order column.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows to group.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying one group.")),
            CatalogFieldSpec::required(
                Text("order"),
                Text("Order column maximized within each group."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let rows = extend(from="function", values={pos: 1}); let example = group-max(from=rows, keys=[file], order=pos); emit example subject file key(span);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::GroupOrdinal,
        name: Text("group-ordinal"),
        summary: Text(
            "Append each row's zero-based ordinal within its key group ordered by the order column.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows to rank within groups.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying one group.")),
            CatalogFieldSpec::required(Text("order"), Text("Order column sorting each group.")),
            CatalogFieldSpec::required(Text("output"), Text("Output ordinal column.")),
        ],
        notes: &[],
        example: Text(
            r#"let rows = extend(from="function", values={pos: 1}); let example = group-ordinal(from=rows, keys=[file], order=pos, output=ordinal); emit example subject file key(ordinal);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Order,
        name: Text("order"),
        summary: Text(
            "Sort rows within partitions and append position, rank, and step-distance columns.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input rows.")),
            CatalogFieldSpec::required(Text("keys"), Text("Columns identifying each partition.")),
            CatalogFieldSpec::required(Text("by"), Text("Comparison keys in decreasing priority.")),
            CatalogFieldSpec::required(Text("position"), Text("Output position column.")),
            CatalogFieldSpec::required(Text("rank"), Text("Output rank column.")),
            CatalogFieldSpec::required(
                Text("step"),
                Text("Output distance between successive ranks."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = order(from="function", keys=[file], by=[name], position=pos, rank=rk, step=st); emit example subject file key(pos);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Prefixes,
        name: Text("prefixes"),
        summary: Text("Emit one row for each separator-delimited prefix of a text column."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Input rows.")),
            CatalogFieldSpec::required(Text("text"), Text("Text column to split into prefixes.")),
            CatalogFieldSpec::required(Text("separator"), Text("Delimiter separating segments.")),
            CatalogFieldSpec::required(Text("output"), Text("Output prefix column.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = prefixes(from="function", text=name, separator=".", output=prefix); emit example subject file key(prefix);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Capture,
        name: Text("capture"),
        summary: Text("Match paths and append named nonempty captures."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows containing a path.")),
            CatalogFieldSpec::required(Text("path"), Text("Path column to match.")),
            CatalogFieldSpec::required(
                Text("pattern"),
                Text("Anchored path pattern with named slots."),
            ),
            CatalogFieldSpec::required(
                Text("captures"),
                Text("Output capture columns in pattern order."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = capture(from="function", path=file, pattern="docs/{page}.md", captures=[page]); emit example subject file key(page);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Words,
        name: Text("words"),
        summary: Text(
            "Split a text column into lower case words, one row for each, where letters and digits end and begin.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows containing a text.")),
            CatalogFieldSpec::required(Text("text"), Text("Text column to split.")),
            CatalogFieldSpec::required(Text("word"), Text("Output column holding each word.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = words(from="comment", text=text, word=each); emit example subject file key(each);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Rank,
        name: Text("rank"),
        summary: Text(
            "Append the place of the first of an ordered list of sets of text that holds the text of a column, the first set being 0. A row whose text no set holds is dropped.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Rows containing a text.")),
            CatalogFieldSpec::required(Text("column"), Text("Text column to rank.")),
            CatalogFieldSpec::required(
                Text("sets"),
                Text("Parameter of type list<set<string>>: the sets, in order."),
            ),
            CatalogFieldSpec::required(Text("output"), Text("Output rank column.")),
        ],
        notes: &[],
        example: Text(
            r#"param layers: list<set<string>>; let example = rank(from="defines", column=name, sets=$layers, output=layer); emit example subject file key(layer);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Axis,
        name: Text("axis"),
        summary: Text("Navigate a typed hierarchy and append the related entity."),
        fields: &[
            CatalogFieldSpec::required(
                Text("from"),
                Text("Rows containing starting entities in id."),
            ),
            CatalogFieldSpec::required(
                Text("relation"),
                Text("Typed parent-child edges, in parent and child."),
            ),
            CatalogFieldSpec::required(Text("direction"), Text("Hierarchy direction.")),
            CatalogFieldSpec::required(
                Text("domain"),
                Text("Rows proving valid output entities in id."),
            ),
        ],
        notes: &[
            Text("direction=parent"),
            Text("direction=child"),
            Text("direction=ancestor"),
            Text("direction=descendant"),
            Text("direction=nearest-ancestor"),
            Text("direction=previous-sibling"),
            Text("direction=next-sibling"),
        ],
        example: Text(
            r#"let example = axis(from="syntax-tree", relation="syntax-child", direction=ancestor, domain="syntax-tree"); emit example subject file key(related);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Follow,
        name: Text("follow"),
        summary: Text(
            "Follow directed edges across one or more hops within optional partition keys.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("edges"), Text("Directed edge rows.")),
            CatalogFieldSpec::required(Text("source"), Text("Edge source column.")),
            CatalogFieldSpec::required(Text("destination"), Text("Edge destination column.")),
            CatalogFieldSpec::optional(
                Text("keys"),
                Text("Optional columns defining independent graph partitions."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = follow(edges="source-dependency", source=source, destination=target); emit example subject source key(target);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Closure,
        name: Text("closure"),
        summary: Text("Transitively reachable pairs within optional exact key partitions."),
        fields: &[
            CatalogFieldSpec::required(Text("edges"), Text("Directed edge rows.")),
            CatalogFieldSpec::required(Text("source"), Text("Edge source.")),
            CatalogFieldSpec::required(Text("destination"), Text("Edge destination.")),
            CatalogFieldSpec::optional(
                Text("keys"),
                Text(
                    "Optional columns defining independent exact graph partitions, in output order.",
                ),
            ),
        ],
        notes: &[],
        example: Text(
            r#"let example = closure(edges="source-dependency", source=source, destination=target); emit example subject source key(target);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Rows,
        name: Text("rows"),
        summary: Text(
            "The rows a `list<table>` parameter holds: one for each table, a text column for each key named.",
        ),
        fields: &[
            CatalogFieldSpec::required(
                Text("from"),
                Text("Parameter of type list<table>: the tables, each a row."),
            ),
            CatalogFieldSpec::required(
                Text("columns"),
                Text("The keys whose values fill the columns, in order; every table has each."),
            ),
        ],
        notes: &[],
        example: Text(
            r#"param reexports: list<table>; let example = rows(from=$reexports, columns=["resource", "path"]); emit example subject path key(resource);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::SubtreeClass,
        name: Text("subtree-class"),
        summary: Text("Classify each root by structural equivalence of the subtree below it."),
        fields: &[
            CatalogFieldSpec::required(Text("from"), Text("Root rows.")),
            CatalogFieldSpec::required(Text("relation"), Text("Tree edges relation.")),
            CatalogFieldSpec::required(Text("labels"), Text("Nodes and their labels.")),
            CatalogFieldSpec::required(Text("leaves"), Text("Leaves and their labels.")),
            CatalogFieldSpec::required(Text("label"), Text("Label columns of a node.")),
            CatalogFieldSpec::joined(
                Text("leaf"),
                Text("label"),
                Text("Label columns of a leaf."),
            ),
            CatalogFieldSpec::required(Text("step"), Text("Edge columns identifying each step.")),
            CatalogFieldSpec::required(Text("output"), Text("Output class column.")),
            CatalogFieldSpec::required(Text("id"), Text("Node column of labels and leaves.")),
            CatalogFieldSpec::required(Text("parent"), Text("Parent column of an edge.")),
            CatalogFieldSpec::required(Text("child"), Text("Child column of an edge.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = subtree-class(from="syntax-tree", relation="syntax-child", labels="syntax-tree", leaves="syntax-tree", label=[kind], leaf-label=[kind,text], step=[ordinal], output=class, id=id, parent=parent, child=child); emit example subject file key(class);"#,
        ),
    },
    CatalogOperatorSpec {
        operator: OperatorName::Cycles,
        name: Text("cycles"),
        summary: Text(
            "Directed graph cycles: one row for each entity that can reach itself, with the entity in both columns; two files that import each other give two rows.",
        ),
        fields: &[
            CatalogFieldSpec::required(Text("edges"), Text("Directed edge rows.")),
            CatalogFieldSpec::required(Text("source"), Text("Edge source.")),
            CatalogFieldSpec::required(Text("destination"), Text("Edge destination.")),
        ],
        notes: &[],
        example: Text(
            r#"let example = cycles(edges="source-dependency", source=source, destination=target); emit example subject source key(target);"#,
        ),
    },
];
