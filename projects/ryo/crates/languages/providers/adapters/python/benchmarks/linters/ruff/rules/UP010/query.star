load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "__future__"), a.has(field("name", "identifier", text = ["absolute_import", "division", "generators", "generator_stop", "nested_scopes", "print_function", "unicode_literals", "with_statement"])).no(field("asname", "identifier"))).has(a.binding_reads.is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["UP010"]),
)
