def arm0():
    nr = field("name-ref", "name-ref", text = "unwrap_or_default")
    return select.ast("method-call-expr").has(nr, field("arg-list", "arg-list").no(field("args"))).no(field("receiver", "field-expr"), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = ["get", "get_mut", "remove", "pop", "pop_front", "pop_back", "first", "last", "front", "back", "next", "next_back", "nth", "min", "max", "min_by", "max_by", "min_by_key", "max_by_key", "find", "rfind", "position", "rposition", "take", "peek", "strip_prefix", "strip_suffix", "split_once", "rsplit_once", "split_at_checked", "checked_add", "checked_sub", "checked_mul", "checked_div", "checked_rem", "parent", "file_name", "file_stem", "extension"])), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = ["copied", "cloned", "as_deref", "as_ref", "map", "filter"]), field("receiver", "field-expr")), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = ["copied", "cloned", "as_deref", "as_ref", "map", "filter"]), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = ["get", "get_mut", "remove", "pop", "pop_front", "pop_back", "first", "last", "front", "back", "next", "next_back", "nth", "min", "max", "min_by", "max_by", "min_by_key", "max_by_key", "find", "rfind", "position", "rposition", "take", "peek", "strip_prefix", "strip_suffix", "split_once", "rsplit_once", "split_at_checked", "checked_add", "checked_sub", "checked_mul", "checked_div", "checked_rem", "parent", "file_name", "file_stem", "extension"])))).emit(nr)

def arm1():
    nr = field("name-ref", "name-ref", text = "unwrap_or_default")
    return select.ast("path").has(field("segment", "path-segment").has(nr), field("qualifier", "path").has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = "Result")))).emit(nr)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
