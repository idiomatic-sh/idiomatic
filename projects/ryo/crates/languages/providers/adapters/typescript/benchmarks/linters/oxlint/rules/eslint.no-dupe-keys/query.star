load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    p1 = after_same("static_name", "property")
    n = field("key", ["identifier", "literal", "template-literal"])
    b = field("key", ["identifier", "literal", "template-literal"])
    return select.ast("property").has(parent("object-expression"), p1.has(n).last(), b).has(p1.static_name.is_(not_("__proto__"))).emit(n).keyed(b)

def arm1():
    p2 = select.ast("property", static_name = "__proto__")
    n = field("key", ["identifier", "literal", "template-literal"])
    b = field("key", ["identifier", "literal", "template-literal"])
    return p2.has(parent("object-expression"), after_same("static_name", "property").has(n).no(field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?__proto__[\x22']?$")).no(prior("punctuator"))).last(), b).no(field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?__proto__[\x22']?$")).no(prior("punctuator"))).emit(n).keyed(b)

def arm2():
    n = field("key", ["identifier", "literal", "template-literal"])
    b = field("key", ["identifier", "literal", "template-literal"])
    return select.ast("property", starts_with = "set").has(parent("object-expression"), child(["identifier-token", "keyword"], text = "set"), after_same("static_name", "property").has(child(["identifier-token", "keyword"], text = "get"), n), b).emit(n).keyed(b)

def arm3():
    n = field("key", ["identifier", "literal", "template-literal"])
    b = field("key", ["identifier", "literal", "template-literal"])
    return select.ast("property", starts_with = "get").has(parent("object-expression"), child(["identifier-token", "keyword"], text = "get"), after_same("static_name", "property").has(child(["identifier-token", "keyword"], text = "set"), n), b).emit(n).keyed(b)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-dupe-keys"]),
)
