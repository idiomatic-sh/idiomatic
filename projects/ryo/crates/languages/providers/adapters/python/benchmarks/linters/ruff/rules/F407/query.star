load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    m = field("module", "identifier")
    a = field("names", "alias")
    n = field("name", "identifier")
    return select.ast("import-from").has(m, a.has(n)).has(m.static_name.is_("__future__"), n.static_name.is_(not_(["nested_scopes", "generators", "division", "absolute_import", "with_statement", "print_function", "unicode_literals", "barry_as_FLUFL", "generator_stop", "annotations"]))).emit(a)

def arm1():
    m = field("module", "identifier")
    s = field("name", "star")
    return select.ast("import-from").has(m, field("names", "alias").has(s)).has(m.static_name.is_("__future__")).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F407"]),
)
