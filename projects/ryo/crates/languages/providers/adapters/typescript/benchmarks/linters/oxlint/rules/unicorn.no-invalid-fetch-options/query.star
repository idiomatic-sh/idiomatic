load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void")))).no(field("properties", "spread-element"), field("properties", "property").has(field("key", "identifier", text = "method")))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start)).emit(n)

def arm1():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    m = field("value", ["literal", "template-literal"])
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void"))), field("properties", "property").has(field("key", "identifier", text = "method"), m.no(contains("template", matches = r"\x5c"))).last()).no(field("properties", "spread-element"))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start), m.string_decoded.matches(r"(?i)^(GET|HEAD)$")).emit(n)

def arm2():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    x = field("value", "identifier")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void"))), field("properties", "property").has(field("key", "identifier", text = "method"), x).last()).no(field("properties", "spread-element"))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start), x.binding_depth.is_(1), x.binding_target.is_("string"), x.string_decoded.matches(r"(?i)^(GET|HEAD)$")).emit(n)

def arm3():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    x = field("value", "identifier")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void"))), field("properties", "property").has(field("key", "identifier", text = "method"), x).last()).no(field("properties", "spread-element"))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start), x.binding_depth.is_(1), x.binding_target.is_("template"), x.string_escaped.is_(0), x.string_decoded.matches(r"(?i)^(GET|HEAD)$")).emit(n)

def arm4():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void"))), field("properties", "property").has(field("key", "identifier", text = "method"), field("value", "identifier").has(declaration("identifier").has(parent(["function-declaration", "function-expression", "arrow-function-expression"])).no(field("type-annotation")))).last()).no(field("properties", "spread-element"))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start)).emit(n)

def arm5():
    lastBody = field("key", "identifier", text = "body")
    n = field("key", "identifier", text = "body")
    m = contains("template-literal")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = ["fetch", "Request"]), field("arguments", "object-expression").has(field("properties", "property").has(lastBody).last(), field("properties", "property").has(n).no(field("value", "identifier", text = "undefined"), field("value", "literal", text = "null"), field("value", "unary-expression").has(field("operator", "keyword", text = "void"))), field("properties", "property").has(field("key", "identifier", text = "method"), field("value", "identifier").has(declaration("identifier").has(parent(["function-declaration", "function-expression", "arrow-function-expression"]), field("type-annotation", "ts-type-annotation").has(m.has(m.string_decoded.matches(r"(?i)^(GET|HEAD)$")))))).last()).no(field("properties", "spread-element"))).count(child("punctuator", text = "("), 1).count(field("arguments"), 2).has(n.start.is_(lastBody.start)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["no-invalid-fetch-options"]),
)
