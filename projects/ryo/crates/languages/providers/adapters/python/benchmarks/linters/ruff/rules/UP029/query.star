load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = ["builtins", "six.moves.builtins"]), a.has(field("name", "identifier", text = ["ascii", "bytes", "chr", "dict", "filter", "hex", "input", "int", "isinstance", "list", "map", "max", "min", "next", "object", "oct", "open", "pow", "range", "round", "str", "super", "zip"])).no(field("asname", "identifier"))).no(child("dot")).has(a.binding_access.is_("declaration"))

def arm1():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "io"), a.has(field("name", "identifier", text = "open")).no(field("asname", "identifier"))).no(child("dot")).has(a.binding_access.is_("declaration"))

def arm2():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "six"), a.has(field("name", "identifier", text = ["callable", "next"])).no(field("asname", "identifier"))).no(child("dot")).has(a.binding_access.is_("declaration"))

def arm3():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "six.moves"), a.has(field("name", "identifier", text = ["filter", "input", "map", "range", "zip"])).no(field("asname", "identifier"))).has(a.binding_access.is_("declaration"))

def arm4():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "six.moves.builtins"), a.has(field("name", "identifier", text = ["*", "ascii", "bytes", "chr", "dict", "filter", "hex", "input", "int", "isinstance", "list", "map", "max", "min", "next", "object", "oct", "open", "pow", "range", "round", "str", "super", "zip"])).no(field("asname", "identifier"))).has(a.binding_access.is_("declaration"))

def arm5():
    d = child("dot")
    m = field("module", "identifier")
    return select.ast("import-from").has(d, m).has(d.end.is_(le(m.start)))

QUERY = query(
    [
        select.ast("import-from").has(field("module", "identifier", text = ["builtins", "six.moves.builtins"]), field("names", "alias").has(field("name", "identifier", text = "*")).no(field("asname", "identifier"))).no(child("dot")),
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    unless = arm5(),
    suppress = suppress(["UP029"]),
)
