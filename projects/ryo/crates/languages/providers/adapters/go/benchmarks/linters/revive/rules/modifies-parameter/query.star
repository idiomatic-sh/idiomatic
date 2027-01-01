load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = child("identifier", text = not_("_"), binding_kind = "parameter")
    return select.ast("assignment-statement").has(field("left", "expression-list").has(id)).emit(id)

def arm1():
    id = child("identifier", text = not_("_"), binding_access = "write", binding_kind = "parameter")
    return select.ast("short-var-declaration").has(field("left", "expression-list").has(id).count(child(), gt(1))).emit(id)

def arm2():
    id = child("identifier", text = not_("_"), binding_kind = "parameter")
    return select.ast(["inc-statement", "dec-statement"]).has(id).emit(id)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["modifies-parameter"]),
)
