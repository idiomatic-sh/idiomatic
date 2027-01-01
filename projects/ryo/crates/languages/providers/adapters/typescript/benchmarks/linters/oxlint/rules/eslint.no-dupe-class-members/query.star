load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    b = field("key", ["identifier", "literal", "template-literal"])
    n = field("key", ["identifier", "literal", "template-literal"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("class-body").has(field("body", ["method-definition", "property-definition"]).has(b, child(["keyword", "identifier-token"], text = "static"), after(["method-definition", "property-definition"]).has(n, child(["keyword", "identifier-token"], text = "static")).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["identifier-token", "keyword"], text = "get"))).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["identifier-token", "keyword"], text = "get"))).has(n.static_name.is_(b.static_name)).emit(n)

def arm1():
    b = field("key", ["identifier", "literal", "template-literal"])
    n = field("key", ["identifier", "literal", "template-literal"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("class-body").has(field("body", ["method-definition", "property-definition"]).has(b, child(["keyword", "identifier-token"], text = "static"), after(["method-definition", "property-definition"]).has(n, child(["keyword", "identifier-token"], text = "static")).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["identifier-token", "keyword"], text = "set"))).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["identifier-token", "keyword"], text = "set"))).has(n.static_name.is_(b.static_name)).emit(n)

def arm2():
    b = field("key", ["identifier", "literal", "template-literal"])
    n = field("key", ["identifier", "literal", "template-literal"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("class-body").has(field("body", ["method-definition", "property-definition"]).has(b, after(["method-definition", "property-definition"]).has(n).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["keyword", "identifier-token"], text = "static"), field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?constructor[\x22']?$")).no(prior("punctuator")), child(["identifier-token", "keyword"], text = "get"))).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["keyword", "identifier-token"], text = "static"), field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?constructor[\x22']?$")).no(prior("punctuator")), child(["identifier-token", "keyword"], text = "get"))).has(n.static_name.is_(b.static_name)).emit(n)

def arm3():
    b = field("key", ["identifier", "literal", "template-literal"])
    n = field("key", ["identifier", "literal", "template-literal"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("class-body").has(field("body", ["method-definition", "property-definition"]).has(b, after(["method-definition", "property-definition"]).has(n).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["keyword", "identifier-token"], text = "static"), field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?constructor[\x22']?$")).no(prior("punctuator")), child(["identifier-token", "keyword"], text = "set"))).no(field("key", "template-literal").has(field("expressions")), field("key", "identifier").has(prior("punctuator", text = "[")), child(["keyword", "identifier-token"], text = "static"), field("key", ["identifier", "literal"]).has(child(["identifier-token", "string"], matches = r"^[\x22']?constructor[\x22']?$")).no(prior("punctuator")), child(["identifier-token", "keyword"], text = "set"))).has(n.static_name.is_(b.static_name)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-dupe-class-members"]),
)
