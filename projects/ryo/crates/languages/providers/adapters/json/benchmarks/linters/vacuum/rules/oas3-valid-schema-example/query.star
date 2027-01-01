def arm0():
    em = select.ast("member")
    ev = field("value", "string")
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["integer", "number", "boolean", "array", "object"]))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm1():
    em = select.ast("member")
    ev = field("value", "number")
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["string", "boolean", "array", "object"]))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm2():
    em = select.ast("member")
    ev = field("value", "number", numeric_float = 1)
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = "integer"))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm3():
    em = select.ast("member")
    ev = field("value", "boolean")
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["string", "integer", "number", "array", "object"]))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm4():
    em = select.ast("member")
    ev = field("value", "array")
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["string", "integer", "number", "boolean", "object"]))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm5():
    em = select.ast("member")
    ev = field("value", "object")
    return em.has(ev, parent("object").has(child("member", static_name = "type").has(field("value", "string", static_name = ["string", "integer", "number", "boolean", "array"]))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

def arm6():
    em = select.ast("member")
    ev = field("value", "string")
    return em.has(ev, parent("object").has(child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = ev.static_name)))), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))).has(em.static_name.is_("example")).emit(ev)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
)
