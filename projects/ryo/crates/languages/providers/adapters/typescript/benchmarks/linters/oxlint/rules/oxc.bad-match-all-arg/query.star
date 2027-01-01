load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = "matchAll")
    r = field("arguments", ["identifier", "literal"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.first()).has(r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

def arm1():
    n = field("property", "identifier", text = "matchAll")
    r = field("arguments", ["call-expression", "new-expression"])
    c = field("callee", "identifier", text = "RegExp")
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.has(c).first()).has(c.binding_state.is_("builtin"), r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

def arm2():
    n = field("property", "identifier", text = "matchAll")
    r = field("arguments", ["call-expression", "new-expression"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.has(field("callee", "member-expression")).first()).has(r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

def arm3():
    n = field("property", ["literal", "template-literal"])
    r = field("arguments", ["identifier", "literal"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.first()).has(n.string_decoded.is_("matchAll"), r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

def arm4():
    n = field("property", ["literal", "template-literal"])
    r = field("arguments", ["call-expression", "new-expression"])
    c = field("callee", "identifier", text = "RegExp")
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.has(c).first()).has(n.string_decoded.is_("matchAll"), c.binding_state.is_("builtin"), r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

def arm5():
    n = field("property", ["literal", "template-literal"])
    r = field("arguments", ["call-expression", "new-expression"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), r.has(field("callee", "member-expression")).first()).has(n.string_decoded.is_("matchAll"), r.pattern_flags.matches(r"^[dimsuvy]*$")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["bad-match-all-arg"]),
)
