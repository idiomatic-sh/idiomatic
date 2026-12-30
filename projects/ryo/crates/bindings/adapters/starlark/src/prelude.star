# Built-in 5-concept Ryo Query Builder prelude for Starlark scripts.

def _str_list(value):
    if value == None:
        return []
    if type(value) == "string":
        return [value]
    return list(value)

def _kinds_spec(kinds):
    if type(kinds) == "dict":
        return kinds
    if kinds == "*":
        return {"_t": "kind_any"}
    return {"_t": "kind_only", "kinds": _str_list(kinds)}

def except_kinds(kinds):
    return {"_t": "kind_except", "kinds": _str_list(kinds)}

def file_filter(
        path_globs = [], exclude_path_globs = [], path_matches = [], path_excludes = [],
        path_prefixes = [], path_suffixes = [], executable = "any", readable = "any",
        module_globs = []):
    return {
        "_t": "file_filter",
        "path_globs": list(path_globs),
        "exclude_path_globs": list(exclude_path_globs),
        "path_matches": list(path_matches),
        "path_excludes": list(path_excludes),
        "path_prefixes": list(path_prefixes),
        "path_suffixes": list(path_suffixes),
        "executable": executable,
        "readable": readable,
        "module_globs": list(module_globs),
    }

# --- Inline test constructors ---

def fact_text(prop, op, value):
    return {"_t": "fact_text", "prop": prop, "op": op, "value": value}

def fact_text_set(prop, membership, values):
    return {"_t": "fact_text_set", "prop": prop, "membership": membership, "values": list(values)}

def fact_num(prop, op, value):
    return {"_t": "fact_num", "prop": prop, "op": op, "value": value}

def fact_pattern(prop, polarity, pattern):
    return {"_t": "fact_pattern", "prop": prop, "polarity": polarity, "pattern": pattern}

def join_test(other, other_prop, self_prop, op):
    return {"_t": "join_test", "other": other, "other_prop": other_prop, "self_prop": self_prop, "op": op}

def test_tag(kinds):
    return {"_t": "test_tag", "values": _str_list(kinds)}

def test_op(ops):
    return {"_t": "test_op", "values": _str_list(ops)}

def test_exclude_op(ops):
    return {"_t": "test_exclude_op", "values": _str_list(ops)}

def test_text(value):
    return {"_t": "test_text", "value": value}

def test_text_in(values):
    return {"_t": "test_text_in", "values": list(values)}

def test_text_not_in(values):
    return {"_t": "test_text_not_in", "values": list(values)}

def test_starts_with(value):
    return {"_t": "test_starts_with", "value": value}

def test_not_starts_with(value):
    return {"_t": "test_not_starts_with", "value": value}

def test_ends_with(value):
    return {"_t": "test_ends_with", "value": value}

def test_not_ends_with(value):
    return {"_t": "test_not_ends_with", "value": value}

def test_line(n):
    return {"_t": "test_line", "value": n}

def test_line_head():
    return {"_t": "test_line_head"}

def test_matches(pattern):
    return {"_t": "test_matches", "value": pattern}

def test_excludes(pattern):
    return {"_t": "test_excludes", "value": pattern}

def test_capture(pattern):
    return {"_t": "test_capture", "value": pattern}

def _collect_node_tests(
        tests, op, exclude_op, tag, text, text_in, text_not_in,
        starts_with, not_starts_with, ends_with, not_ends_with, line, line_head):
    out = list(tests)
    if tag != None:
        out.append(test_tag(tag))
    if op != None:
        out.append(test_op(op))
    if exclude_op != None:
        out.append(test_exclude_op(exclude_op))
    if text != None:
        out.append(test_text(text))
    if text_in != None:
        out.append(test_text_in(text_in))
    if text_not_in != None:
        out.append(test_text_not_in(text_not_in))
    if starts_with != None:
        out.append(test_starts_with(starts_with))
    if not_starts_with != None:
        out.append(test_not_starts_with(not_starts_with))
    if ends_with != None:
        out.append(test_ends_with(ends_with))
    if not_ends_with != None:
        out.append(test_not_ends_with(not_ends_with))
    if line != None:
        out.append(test_line(line))
    if line_head:
        out.append(test_line_head())
    return out

def _collect_lexical_tests(
        tests, text, text_in, text_not_in, starts_with, not_starts_with,
        ends_with, not_ends_with, line, line_head, matches, excludes, capture):
    out = list(tests)
    if text != None:
        out.append(test_text(text))
    if text_in != None:
        out.append(test_text_in(text_in))
    if text_not_in != None:
        out.append(test_text_not_in(text_not_in))
    if starts_with != None:
        out.append(test_starts_with(starts_with))
    if not_starts_with != None:
        out.append(test_not_starts_with(not_starts_with))
    if ends_with != None:
        out.append(test_ends_with(ends_with))
    if not_ends_with != None:
        out.append(test_not_ends_with(not_ends_with))
    if line != None:
        out.append(test_line(line))
    if line_head:
        out.append(test_line_head())
    if matches != None:
        out.append(test_matches(matches))
    if excludes != None:
        out.append(test_excludes(excludes))
    if capture != None:
        out.append(test_capture(capture))
    return out

def _collect_node_edges(edges, fields):
    out = list(edges)
    if fields != None:
        for fname, target in fields.items():
            out.append(field(fname, target))
    return out

# --- Anchors ---

def node(
        kinds, bind = None, tests = [], edges = [], op = None, exclude_op = None, tag = None,
        text = None, text_in = None, text_not_in = None, starts_with = None,
        not_starts_with = None, ends_with = None, not_ends_with = None,
        line = None, line_head = False, fields = None):
    return {
        "_t": "node",
        "kinds": _kinds_spec(kinds),
        "bind": bind,
        "tests": _collect_node_tests(
            tests, op, exclude_op, tag, text, text_in, text_not_in,
            starts_with, not_starts_with, ends_with, not_ends_with, line, line_head,
        ),
        "edges": _collect_node_edges(edges, fields),
    }

def element(
        kinds, bind = None, tests = [], edges = [], op = None, exclude_op = None, tag = None,
        text = None, text_in = None, text_not_in = None, starts_with = None,
        not_starts_with = None, ends_with = None, not_ends_with = None,
        line = None, line_head = False, fields = None):
    return {
        "_t": "element",
        "kinds": _kinds_spec(kinds),
        "bind": bind,
        "tests": _collect_node_tests(
            tests, op, exclude_op, tag, text, text_in, text_not_in,
            starts_with, not_starts_with, ends_with, not_ends_with, line, line_head,
        ),
        "edges": _collect_node_edges(edges, fields),
    }

def token(
        kinds, bind = None, tests = [], edges = [], text = None, text_in = None,
        text_not_in = None, starts_with = None, not_starts_with = None,
        ends_with = None, not_ends_with = None, line = None, line_head = False,
        matches = None, excludes = None, capture = None):
    return {
        "_t": "token",
        "kinds": _kinds_spec(kinds),
        "bind": bind,
        "tests": _collect_lexical_tests(
            tests, text, text_in, text_not_in, starts_with, not_starts_with,
            ends_with, not_ends_with, line, line_head, matches, excludes, capture,
        ),
        "edges": list(edges),
    }

def outside(kinds):
    return {"_t": "outside", "kinds": _str_list(kinds)}

def inside(kinds):
    return {"_t": "inside", "kinds": _str_list(kinds)}

def line_edge(axis, target, seal = "exists"):
    return {"_t": "line_edge", "axis": axis, "target": target, "seal": seal}

def line_anchor(
        scope = None, bind = None, tests = [], edges = [], text = None, text_in = None,
        text_not_in = None, starts_with = None, not_starts_with = None,
        ends_with = None, not_ends_with = None, line = None, line_head = False,
        matches = None, excludes = None, capture = None):
    return {
        "_t": "line",
        "scope": scope,
        "bind": bind,
        "tests": _collect_lexical_tests(
            tests, text, text_in, text_not_in, starts_with, not_starts_with,
            ends_with, not_ends_with, line, line_head, matches, excludes, capture,
        ),
        "edges": list(edges),
    }

def file_anchor(
        bind = None, tests = [], edges = [], text = None, text_in = None, text_not_in = None,
        starts_with = None, not_starts_with = None, ends_with = None, not_ends_with = None,
        matches = None, excludes = None, capture = None):
    return {
        "_t": "file",
        "bind": bind,
        "tests": _collect_lexical_tests(
            tests, text, text_in, text_not_in, starts_with, not_starts_with,
            ends_with, not_ends_with, None, False, matches, excludes, capture,
        ),
        "edges": list(edges),
    }

# --- Context edges, seals, paths, keys ---

def count(n):
    return {"_t": "seal_count", "n": n}

def more_than(n):
    return {"_t": "seal_more_than", "n": n}

def through(wrapper_kind, field):
    return {"_t": "path_through", "wrapper_kind": wrapper_kind, "field": field}

def wrapper_branch(kind, field = None, tests = []):
    return {"_t": "wrapper_branch", "kind": kind, "field": field, "tests": list(tests)}

def key_by(sibling, owner, prop):
    return {"_t": "key_by", "sibling": sibling, "owner": owner, "prop": prop}

def edge(
        axis, target, seal = "exists", field = None, through = None,
        through_any = None, outside = None, key = None):
    return {
        "_t": "edge", "axis": axis, "target": target, "seal": seal,
        "field": field, "through": through, "through_any": through_any,
        "outside": outside, "key": key,
    }

def field(name, target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("field", target, seal = seal, field = name, through = through, through_any = through_any, outside = outside, key = key)

def child(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("child", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def contains(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("contains", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def parent(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("parent", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def nearest(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("nearest", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def ancestor(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("ancestor", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def after(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("after", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def before(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("before", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def prev(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("prev", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def next(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("next", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def prior(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("prior", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def leading(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("leading", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def declaration(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("declaration", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

def shadowed(target, seal = "exists", through = None, through_any = None, outside = None, key = None):
    return edge("shadowed", target, seal = seal, through = through, through_any = through_any, outside = outside, key = key)

# --- Fact expressions, control-flow, series, conditions ---

def prop(capture, name):
    return {"_t": "expr_read", "capture": capture, "prop": name}

def fact(capture, syntax_prop):
    return {"_t": "expr_fact", "capture": capture, "prop": syntax_prop}

def literal(s):
    return {"_t": "expr_text", "value": s}

def text_set(xs):
    return {"_t": "expr_text_set", "values": list(xs)}

def num(n):
    return {"_t": "expr_num", "value": n}

def tuple_expr(xs):
    return {"_t": "expr_tuple", "items": list(xs)}

def tuple_set(rows):
    return {"_t": "expr_tuple_set", "rows": [list(row) for row in rows]}

def between(a, b):
    return {"_t": "expr_between", "a": a, "b": b}

def leading_gap(c):
    return {"_t": "expr_leading_gap", "capture": c}

def trailing_gap(c):
    return {"_t": "expr_trailing_gap", "capture": c}

def strip_prefix(e, p):
    return {"_t": "expr_strip_prefix", "expr": e, "value": p}

def strip_suffix(e, s):
    return {"_t": "expr_strip_suffix", "expr": e, "value": s}

def concat(a, b):
    return {"_t": "expr_concat", "a": a, "b": b}

def lower(e):
    return {"_t": "expr_lower", "expr": e}

def natural_key(e):
    return {"_t": "expr_natural_key", "expr": e}

def char_len(e):
    return {"_t": "expr_char_len", "expr": e}

def count_matches(e, re):
    return {"_t": "expr_count_matches", "expr": e, "pattern": re}

def distinct_matches(e, re):
    return {"_t": "expr_distinct_matches", "expr": e, "pattern": re}

def ancestor_count(c, kinds):
    return {"_t": "expr_ancestor_count", "capture": c, "kinds": _str_list(kinds)}

def child_count(c, kinds):
    return {"_t": "expr_child_count", "capture": c, "kinds": _str_list(kinds)}

def maximum(series):
    return {"_t": "expr_maximum", "series": series}

def distinct_count(series):
    return {"_t": "expr_distinct_count", "series": series}

def first_in_file(e):
    return {"_t": "expr_first_in_file", "expr": e}

def prev_in_file(e):
    return {"_t": "expr_prev_in_file", "expr": e}

def prior_count_in_file(e):
    return {"_t": "expr_prior_count_in_file", "expr": e}

def count_in_file(e):
    return {"_t": "expr_count_in_file", "expr": e}

def add(a, b):
    return {"_t": "expr_add", "a": a, "b": b}

def sub(a, b):
    return {"_t": "expr_sub", "a": a, "b": b}

def path_void():
    return {"_t": "expr_path_void"}

def path_before(targets, child, parent):
    return {"_t": "expr_path_before", "targets": _str_list(targets), "child": child, "parent": parent}

def flow_step_op(step_index, operator):
    return {"_t": "flow_step_op", "step_index": step_index, "operator": operator}

def flow_selector(kinds, operators = [], selection = "all"):
    return {"_t": "flow_selector", "kinds": _str_list(kinds), "operators": list(operators), "selection": selection}

def path_count(test, selectors):
    return {"_t": "expr_path_count", "test": test, "selectors": list(selectors)}

def series_start(c):
    return {"_t": "series_start", "capture": c}

def series_col(c, syntax_prop):
    return {"_t": "series_col", "capture": c, "prop": syntax_prop}

def series_diff(a, b):
    return {"_t": "series_diff", "a": a, "b": b}

def series_prior_max(a, b):
    return {"_t": "series_prior_max", "a": a, "b": b}

def series_value(e):
    return {"_t": "series_value", "expr": e}

def cond(left, op, right):
    return {"_t": "cond", "left": left, "op": op, "right": right}

def or_group(branches):
    return {"_t": "or_group", "branches": [list(branch) for branch in branches]}

# --- Clauses, Arms, Extents, Suppressions, Stage-1 & Stage-2 ---

def clause(root, files = None, where = [], or_groups = []):
    return {"_t": "clause", "root": root, "files": files, "where": list(where), "or_groups": list(or_groups)}

def start_of(c):
    return {"_t": "bound_start", "capture": c}

def end_of(c):
    return {"_t": "bound_end", "capture": c}

def line_start_of(c):
    return {"_t": "bound_line_start", "capture": c}

def next_line_of(c):
    return {"_t": "bound_next_line", "capture": c}

def span_to(other):
    return {"_t": "extent_span", "other": other}

def keyed(key):
    return {"_t": "extent_keyed", "key": key}

def bounds(start_bound, end_bound):
    return {"_t": "extent_bounds", "start": start_bound, "end": end_bound}

def suppress_binding(capture):
    return {"_t": "suppress_binding", "capture": capture}

def suppress_scoped(arg, scope = "finding"):
    return {"_t": "suppress_scoped", "arg": arg, "scope": scope}

def suppress_comments(rules, directive, entry):
    return {"_t": "suppress_comments", "rules": _str_list(rules), "directive": directive, "entry": entry}

def audit_comments(rules, directive, entry):
    return {"_t": "audit_comments", "rules": _str_list(rules), "directive": directive, "entry": entry}

def emit(clause, primary, extent = "primary", suppress = None):
    return {"_t": "arm_emit", "clause": clause, "primary": primary, "extent": extent, "suppress": suppress}

def exclude(clause, target):
    return {"_t": "arm_exclude", "clause": clause, "target": target}

def exclude_keyed(clause, target, key):
    return {"_t": "arm_exclude_keyed", "clause": clause, "target": target, "key": key}

def exclude_span(clause, start, end):
    return {"_t": "arm_exclude_span", "clause": clause, "start": start, "end": end}

def query(arms):
    arm_list = [arms] if type(arms) == "dict" else list(arms)
    return {"_t": "query", "arms": arm_list}

def col_scalar(name, expr):
    return {"_t": "col_scalar", "name": name, "expr": expr}

def col_span(name, capture):
    return {"_t": "col_span", "name": name, "capture": capture}

def col_hull(name, start, end):
    return {"_t": "col_hull", "name": name, "start": start, "end": end}

def extract(clause, relation, columns, suppress = None):
    return {"_t": "extract", "clause": clause, "relation": relation, "columns": list(columns), "suppress": suppress}

def binding(alias, relation):
    return {"_t": "cmp_binding", "alias": alias, "relation": relation}

def col(alias, column):
    return {"_t": "cmp_col", "alias": alias, "column": column}

def cmp_text(s):
    return {"_t": "cmp_text", "value": s}

def cmp_num(n):
    return {"_t": "cmp_num", "value": n}

def cmp_text_set(xs):
    return {"_t": "cmp_text_set", "values": list(xs)}

def cmp_num_set(xs):
    return {"_t": "cmp_num_set", "values": list(xs)}

def cmp_tuple(xs):
    return {"_t": "cmp_tuple", "items": list(xs)}

def cmp_tuple_set(rows):
    return {"_t": "cmp_tuple_set", "rows": [list(row) for row in rows]}

def cmp_concat(a, b):
    return {"_t": "cmp_concat", "a": a, "b": b}

def cmp_capture(e, re):
    return {"_t": "cmp_capture", "expr": e, "pattern": re}

def cmp_lower(e):
    return {"_t": "cmp_lower", "expr": e}

def cmp_strip_prefix(e, p):
    return {"_t": "cmp_strip_prefix", "expr": e, "value": p}

def cmp_strip_suffix(e, s):
    return {"_t": "cmp_strip_suffix", "expr": e, "value": s}

def cmp_char_len(e):
    return {"_t": "cmp_char_len", "expr": e}

def cmp_natural_key(e):
    return {"_t": "cmp_natural_key", "expr": e}

def cmp_add(a, b):
    return {"_t": "cmp_add", "a": a, "b": b}

def cmp_sub(a, b):
    return {"_t": "cmp_sub", "a": a, "b": b}

def cmp_true():
    return {"_t": "cmp_true"}

def cmp_and(a, b):
    return {"_t": "cmp_and", "a": a, "b": b}

def cmp_or(a, b):
    return {"_t": "cmp_or", "a": a, "b": b}

def cmp_cond(left, op, right):
    return {"_t": "cmp_cond", "left": left, "op": op, "right": right}

def cmp_exists(binding, pred):
    return {"_t": "cmp_exists", "binding": binding, "pred": pred}

def cmp_not_exists(binding, pred):
    return {"_t": "cmp_not_exists", "binding": binding, "pred": pred}

def cmp_count(binding, pred, op, rhs, distinct = None):
    return {"_t": "cmp_count", "binding": binding, "pred": pred, "op": op, "rhs": rhs, "distinct": distinct}

def cmp_cyclic(edge_relation, src, dst, from_expr, to_expr):
    return {"_t": "cmp_cyclic", "edge_relation": edge_relation, "src": src, "dst": dst, "from_expr": from_expr, "to_expr": to_expr}

def cmp_field(name, expr):
    return {"_t": "cmp_field", "name": name, "expr": expr}

def compare(bindings, predicate, anchor_alias, anchor_col, fields = []):
    return {
        "_t": "compare", "bindings": list(bindings), "predicate": predicate,
        "anchor_alias": anchor_alias, "anchor_col": anchor_col, "fields": list(fields),
    }

def multi_query(match = None, extracts = [], compares = []):
    return {"_t": "multi_query", "match": match, "extracts": list(extracts), "compares": list(compares)}
