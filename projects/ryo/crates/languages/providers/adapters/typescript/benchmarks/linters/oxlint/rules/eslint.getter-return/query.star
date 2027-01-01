load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast(["method-definition", "property"]).has(child(["identifier-token", "keyword"], text = "get"), n.has(field("body", "block-statement"))).has(flow_void(n)).emit(n)

def arm1():
    m = field("property", ["identifier", "literal", "template-literal"])
    g = field("key", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(g, n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("defineProperty"), g.static_name.is_("get")).emit(n)

def arm2():
    m = field("property", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(field("key", "identifier"), child("punctuator", text = "["), n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("defineProperty")).emit(n)

def arm3():
    m = field("property", ["identifier", "literal", "template-literal"])
    g = field("key", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(g, n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("defineProperties"), g.static_name.is_("get")).emit(n)

def arm4():
    m = field("property", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(field("key", "identifier"), child("punctuator", text = "["), n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("defineProperties")).emit(n)

def arm5():
    m = field("property", ["identifier", "literal", "template-literal"])
    g = field("key", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(g, n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("create"), g.static_name.is_("get")).emit(n)

def arm6():
    m = field("property", ["identifier", "literal", "template-literal"])
    n = field("value", ["function-expression", "arrow-function-expression"])
    return select.glob("**", path_matches = r"\.[cm]?jsx?$").ast("call-expression").has(field("callee", "member-expression", through = ("chain-expression", "expression")).has(field("object", "identifier", text = ["Object", "Reflect"]), m), field("arguments", "object-expression").has(contains("property").has(field("key", "identifier"), child("punctuator", text = "["), n.has(field("body", "block-statement"))))).has(flow_void(n), m.static_name.is_("create")).emit(n)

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
    suppress = suppress(["getter-return"]),
)
