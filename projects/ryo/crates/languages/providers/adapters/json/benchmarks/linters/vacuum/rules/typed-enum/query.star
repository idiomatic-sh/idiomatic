def arm0():
    em = select.ast("member")
    bad = child(["number", "boolean", "array", "object"])
    return em.has(parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = "string"))), field("value", "array").has(bad)).has(em.static_name.is_("enum")).emit(bad)

def arm1():
    em = select.ast("member")
    bad = child("string")
    return em.has(parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["integer", "number", "boolean"]))), field("value", "array").has(bad)).has(em.static_name.is_("enum")).emit(bad)

def arm2():
    em = select.ast("member")
    bad = child(["boolean", "array", "object"])
    return em.has(parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["integer", "number"]))), field("value", "array").has(bad)).has(em.static_name.is_("enum")).emit(bad)

def arm3():
    em = select.ast("member")
    bad = child("number", numeric_float = 1)
    return em.has(parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = "integer"))), field("value", "array").has(bad)).has(em.static_name.is_("enum")).emit(bad)

def arm4():
    em = select.ast("member")
    bad = child(["number", "array", "object"])
    return em.has(parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = "boolean"))), field("value", "array").has(bad)).has(em.static_name.is_("enum")).emit(bad)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
)
