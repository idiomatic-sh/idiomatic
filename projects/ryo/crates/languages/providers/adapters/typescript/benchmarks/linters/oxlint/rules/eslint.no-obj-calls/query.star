load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    c = field("callee", "identifier", text = ["Math", "JSON", "Reflect", "Atomics", "Intl"])
    return select.ast(["call-expression", "new-expression"]).has(c).count(child("punctuator", text = "("), 1).has(c.binding_state.is_("builtin"))

def arm1():
    g = field("object", "identifier", text = "globalThis")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "member-expression").has(g, field("property", "identifier", text = ["Math", "JSON", "Reflect", "Atomics", "Intl"]))).has(g.binding_state.is_("builtin"))

def arm2():
    g = field("object", "identifier", text = "globalThis")
    p = field("property", ["literal", "template-literal"])
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "member-expression").has(g, p)).has(p.string_decoded.is_(["Math", "JSON", "Reflect", "Atomics", "Intl"]), g.binding_state.is_("builtin"))

def arm3():
    a = field("callee", "identifier")
    return select.ast(["call-expression", "new-expression"]).has(a).has(a.binding_target.is_(["Math", "JSON", "Reflect", "Atomics", "Intl"]))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-obj-calls"]),
)
