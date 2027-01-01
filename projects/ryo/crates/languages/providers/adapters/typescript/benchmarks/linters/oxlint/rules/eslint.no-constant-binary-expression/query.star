load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    id = field("left", "identifier", text = "undefined")
    return select.ast("logical-expression", op = "??").has(id).has(id.binding_state.is_("builtin"))

def arm1():
    name = field("callee", "identifier", text = ["String", "Boolean", "Number", "BigInt", "Object"])
    return select.ast("logical-expression", op = "??").has(field("left", "call-expression").has(name)).has(name.binding_state.is_("builtin"))

def arm2():
    c = field("callee", "identifier")
    return select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "new-expression").has(c)).has(c.binding_state.is_("builtin"))

def arm3():
    c = field("callee", "identifier")
    return select.ast("binary-expression", op = ["===", "!=="]).has(field("right", "new-expression").has(c)).has(c.binding_state.is_("builtin"))

def arm4():
    l = field("left", "identifier", text = "undefined")
    return select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(l, field("right", "literal")).has(l.binding_state.is_("builtin"))

QUERY = query(
    [
        select.ast("logical-expression").has(field("left", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"])),
        select.ast("logical-expression").has(field("left", "unary-expression").has(field("operator", "keyword", text = "void"))),
        select.ast("logical-expression").has(field("left", "unary-expression").has(field("argument", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))),
        arm0(),
        select.ast("logical-expression", op = "??").has(field("left", ["binary-expression", "update-expression", "new-expression", "unary-expression"])),
        arm1(),
        select.ast("logical-expression", op = "??").has(field("left", "logical-expression", op = "??").has(field("right", ["array-expression", "object-expression", "binary-expression", "update-expression", "new-expression", "unary-expression"]))),
        select.ast("logical-expression", op = "??").has(field("left", "assignment-expression", op = "=").has(field("right", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))),
        select.ast("logical-expression", op = "??").has(field("left", "assignment-expression", op = ["-=", "+=", "*=", "/=", "%=", "&=", "|=", "^="])),
        select.ast("logical-expression", op = "??").has(field("left", "sequence-expression").has(field("expressions", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]).no(before()))),
        select.ast("logical-expression", op = "??").has(field("left", "ts-as-expression").has(field("expression", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", ["object-expression", "array-expression", "class-expression", "function-expression", "arrow-function-expression"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("right", ["object-expression", "array-expression", "class-expression", "function-expression", "arrow-function-expression"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "literal", starts_with = "/")),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("right", "literal", starts_with = "/")),
        arm2(),
        arm3(),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "conditional-expression").has(field("consequent", ["object-expression", "array-expression"]), field("alternate", ["object-expression", "array-expression"]))),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("right", "conditional-expression").has(field("consequent", ["object-expression", "array-expression"]), field("alternate", ["object-expression", "array-expression"]))),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "literal", text = ["null", "true", "false"]), field("right", "object-expression")).no(child("punctuator", text = "(")),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "object-expression"), field("right", "literal", text = ["null", "true", "false"])).no(child("punctuator", text = "(")),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "literal", text = ["null", "true", "false"]), field("right", "array-expression").no(field("elements"))),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "array-expression").no(field("elements")), field("right", "literal", text = ["null", "true", "false"])),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "array-expression").count(field("elements"), gt(1))),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "array-expression").count(field("elements"), gt(1)), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "template-literal").no(field("expressions"))),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "template-literal").no(field("expressions")), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "unary-expression", op = "typeof")),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "unary-expression", op = "typeof"), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "binary-expression", op = ["-", "+", "*", "/", "%", "&", "|", "^"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "binary-expression", op = ["-", "+", "*", "/", "%", "&", "|", "^"]), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "unary-expression", op = ["-", "+", "~"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "unary-expression", op = ["-", "+", "~"]), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "literal", text = ["true", "false"]), field("right", "call-expression").has(field("callee", "identifier", text = ["Number", "String", "Object", "BigInt"]))),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "call-expression").has(field("callee", "identifier", text = ["Number", "String", "Object", "BigInt"])), field("right", "literal", text = ["true", "false"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "unary-expression", op = "!").has(field("argument", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"])), field("right", "binary-expression", op = ["-", "+", "*", "/", "%"])),
        select.ast("binary-expression", op = ["===", "!=="]).has(field("left", "binary-expression", op = ["-", "+", "*", "/", "%"]), field("right", "unary-expression", op = "!").has(field("argument", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))),
        select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(field("left", ["literal", "template-literal"]), field("right", ["literal", "template-literal"])),
        select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(field("left", "unary-expression").has(field("argument", "literal")), field("right", ["literal", "template-literal"])),
        select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(field("left", ["literal", "template-literal"]), field("right", "unary-expression").has(field("argument", "literal"))),
        select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(field("left", "unary-expression").has(field("argument", "literal")), field("right", "unary-expression").has(field("argument", "literal"))),
        arm4(),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "object-expression"), field("right", "array-expression")),
        select.ast("binary-expression", op = ["==", "!=", "===", "!=="]).has(field("left", "array-expression"), field("right", "object-expression")),
        select.ast("logical-expression").has(field("left", "logical-expression").has(field("left", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression", "unary-expression"]).no(field("argument", not_(["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))), field("right", ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression", "unary-expression"]).no(field("argument", not_(["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]))))),
    ],
    suppress = suppress(["no-constant-binary-expression"]),
)
