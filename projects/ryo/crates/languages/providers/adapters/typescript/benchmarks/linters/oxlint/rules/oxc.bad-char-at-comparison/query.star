load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    s = child("literal")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "charAt")), parent("binary-expression", op = ["==", "===", "!=", "!=="]).has(s.has(child("string"))).no(child("punctuator", text = "("))).count(field("arguments"), 1).has(s.string_decoded.matches(r"^..+"))

def arm1():
    c = field("property", ["literal", "template-literal"])
    s = child("literal")
    return select.ast("call-expression").has(field("callee", "member-expression").has(c), parent("binary-expression", op = ["==", "===", "!=", "!=="]).has(s.has(child("string"))).no(child("punctuator", text = "("))).count(field("arguments"), 1).has(c.string_decoded.is_("charAt"), s.string_decoded.matches(r"^..+"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["bad-char-at-comparison"]),
)
