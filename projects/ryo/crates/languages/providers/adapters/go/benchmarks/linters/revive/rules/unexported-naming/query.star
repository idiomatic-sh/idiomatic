load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = field("name", ["identifier", "type-identifier"])
    return select.ast(["var-spec", "const-spec", "type-spec", "type-alias"]).has(id, ancestor(["function-declaration", "method-declaration", "func-literal"])).has(id.static_name.matches(r"^[A-Z]")).emit(id)

def arm1():
    id = child("identifier")
    return select.ast("short-var-declaration").has(field("left", "expression-list").has(id), ancestor(["function-declaration", "method-declaration", "func-literal"])).has(id.static_name.matches(r"^[A-Z]"), id.binding_access.is_("declaration")).emit(id)

def arm2():
    id = field("name", "identifier")
    return select.ast(["parameter-declaration", "variadic-parameter-declaration"]).has(id, parent("parameter-list").has(parent(["function-declaration", "method-declaration", "func-literal"]))).has(id.static_name.matches(r"^[A-Z]")).emit(id)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["unexported-naming"]),
)
