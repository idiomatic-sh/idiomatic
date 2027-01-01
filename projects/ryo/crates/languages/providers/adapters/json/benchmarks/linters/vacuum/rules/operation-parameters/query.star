HTTP_METHODS = [
    "get",
    "put",
    "post",
    "delete",
    "options",
    "head",
    "patch",
    "trace",
]

def arm0():
    p2 = child("object")
    n2 = field("value", "string")
    i2 = field("value", "string")
    n1 = field("value", "string")
    i1 = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "name").has(n2).first(), child("member", static_name = "in").has(i2).first(), after("object").has(child("member", static_name = "name").has(n1).first(), child("member", static_name = "in").has(i1).first())))))))))).has(n2.static_name.is_(n1.static_name), i2.static_name.is_(i1.static_name)).emit(p2)

def arm1():
    p2 = child("object")
    n2 = field("value", "string")
    i2 = field("value", "string")
    n1 = field("value", "string")
    i1 = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "name").has(n2).first(), child("member", static_name = "in").has(i2).first(), after("object").has(child("member", static_name = "name").has(n1).first(), child("member", static_name = "in").has(i1).first())))))))))))).has(n2.static_name.is_(n1.static_name), i2.static_name.is_(i1.static_name)).emit(p2)

def arm2():
    p2 = child("object")
    r2 = field("value", "string")
    r1 = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "$ref").has(r2).first(), after("object").has(child("member", static_name = "$ref").has(r1).first())))))))))).has(r2.static_name.is_(r1.static_name)).emit(p2)

def arm3():
    p2 = child("object")
    r2 = field("value", "string")
    r1 = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "$ref").has(r2).first(), after("object").has(child("member", static_name = "$ref").has(r1).first())))))))))))).has(r2.static_name.is_(r1.static_name)).emit(p2)

def arm4():
    p2 = child("object")
    i2 = field("value", "string", static_name = "body")
    i1 = field("value", "string", static_name = "body")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "in").has(i2).first(), after("object").has(child("member", static_name = "in").has(i1).first())))))))))).has(i2.static_name.is_(i1.static_name)).emit(p2)

def arm5():
    p2 = child("object")
    i2 = field("value", "string", static_name = "body")
    i1 = field("value", "string", static_name = "body")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(p2.has(child("member", static_name = "in").has(i2).first(), after("object").has(child("member", static_name = "in").has(i1).first())))))))))))).has(i2.static_name.is_(i1.static_name)).emit(p2)

def arm6():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(k, field("value", "array").has(child("object").has(child("member", static_name = "in").has(field("value", "string", static_name = "body"))), child("object").has(child("member", static_name = "in").has(field("value", "string", static_name = "formData"))))))))))).emit(k)

def arm7():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "parameters").has(k, field("value", "array").has(child("object").has(child("member", static_name = "in").has(field("value", "string", static_name = "body"))), child("object").has(child("member", static_name = "in").has(field("value", "string", static_name = "formData"))))))))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
)
