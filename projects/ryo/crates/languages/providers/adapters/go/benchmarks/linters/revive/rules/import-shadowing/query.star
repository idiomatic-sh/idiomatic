load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = field("name", "identifier", text = not_("_"))
    return select.ast(["var-spec", "const-spec", "type-spec", "type-alias", "function-declaration", "type-parameter-declaration"]).has(id.has(shadowed("import-spec"))).emit(id)

def arm1():
    id = field("name", "identifier", text = not_("_"), binding_access = "declaration")
    return select.ast(["parameter-declaration", "variadic-parameter-declaration"]).has(id.has(shadowed("import-spec"))).emit(id)

def arm2():
    id = child("identifier", text = not_("_"), binding_access = "declaration")
    return select.ast(["short-var-declaration", "range-clause", "receive-statement"]).has(field("left", "expression-list").has(id.has(shadowed("import-spec")))).emit(id)

def arm3():
    id = child("identifier", text = not_("_"))
    return select.ast("type-switch-statement").has(field("alias", "expression-list").has(id.has(shadowed("import-spec")))).emit(id)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["import-shadowing"]),
)
