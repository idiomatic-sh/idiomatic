def arm0():
    m = select.ast("member")
    k = field("name", "string")
    return m.has(k, field("value", "array").count(child(), 1)).has(m.static_name.is_(["anyOf", "oneOf"])).emit(k)

def arm1():
    m = select.ast("member")
    k = field("name", "string")
    return m.has(k, field("value", "array").no(child("object").has(child("member", static_name = "$ref"))).count(child(), 1)).has(m.static_name.is_("allOf")).emit(k)

def arm2():
    m = select.ast("member")
    k = field("name", "string")
    return m.has(k, field("value", "array").count(child(), 1)).no(before(), after()).has(m.static_name.is_("allOf")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
