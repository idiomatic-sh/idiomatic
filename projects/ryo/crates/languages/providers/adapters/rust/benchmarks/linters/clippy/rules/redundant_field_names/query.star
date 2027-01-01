def arm0():
    owner = select.ast("record-expr-field-list")
    n = field("name-ref", "name-ref")
    e = field("expr", "path-expr")
    return owner.has(field("fields", "record-expr-field").has(n, e)).has(n.text.is_(e.text)).emit(n).span(n, e).suppress(suppress_scoped("clippy::redundant_field_names,clippy::style,clippy::all", scope = owner))

def arm1():
    owner = select.ast("record-expr-field-list")
    n = field("name-ref", "name-ref")
    e = field("expr", "path-expr")
    return owner.has(field("fields", "record-expr-field").has(n, e)).has(n.text.is_(strip_prefix(e.text, "r#"))).emit(n).span(n, e).suppress(suppress_scoped("clippy::redundant_field_names,clippy::style,clippy::all", scope = owner))

def arm2():
    owner = select.ast("record-expr-field-list")
    n = field("name-ref", "name-ref")
    e = field("expr", "path-expr")
    return owner.has(field("fields", "record-expr-field").has(n, e)).has(strip_prefix(n.text, "r#").is_(e.text)).emit(n).span(n, e).suppress(suppress_scoped("clippy::redundant_field_names,clippy::style,clippy::all", scope = owner))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
