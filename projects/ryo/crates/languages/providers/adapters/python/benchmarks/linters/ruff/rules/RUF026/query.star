load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("arg", "identifier")
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return select.ast("keyword").has(a, field("value", not_(["constant", "list", "dict", "set", "tuple", "slice", "list-comp", "set-comp", "dict-comp", "generator-exp", "joined-str", "template-str"])), parent("call-arguments").has(c.has(f))).no(after(not_("keyword")), before(not_("keyword"))).has(f.qualified_name.is_("collections.defaultdict"), a.static_name.is_("default_factory")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["RUF026"]),
)
