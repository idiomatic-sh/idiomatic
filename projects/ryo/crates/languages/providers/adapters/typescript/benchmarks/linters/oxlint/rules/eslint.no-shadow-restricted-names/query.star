load("typescript/oxlint/eslint-directives.star", "suppress")

RESTRICTED = [
    "globalThis",
    "NaN",
    "Infinity",
    "arguments",
    "eval",
]

def arm0():
    n = child("identifier-token")
    return select.ast("variable-declarator").has(field("id", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm1():
    n = child("identifier-token")
    return select.ast(["function-declaration", "function-expression", "class-declaration", "class-expression", "ts-declare-function", "ts-module-declaration", "ts-enum-declaration", "ts-interface-declaration", "ts-type-alias-declaration", "ts-import-equals-declaration"]).has(field("id", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm2():
    n = child("identifier-token")
    return select.ast(["function-declaration", "function-expression", "arrow-function-expression", "ts-declare-function", "ts-empty-body-function-expression", "ts-method-signature", "ts-call-signature-declaration", "ts-construct-signature-declaration", "ts-function-type", "ts-constructor-type"]).has(field("params", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm3():
    n = child("identifier-token")
    return select.ast("catch-clause").has(field("param", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm4():
    n = child("identifier-token")
    return select.ast(["import-specifier", "import-default-specifier", "import-namespace-specifier"]).has(field("local", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm5():
    n = child("identifier-token")
    return select.ast("ts-parameter-property").has(field("parameter", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm6():
    n = child("identifier-token")
    return select.ast("ts-type-parameter").has(field("name", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm7():
    n = child("identifier-token")
    return select.ast("ts-mapped-type").has(field("key", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm8():
    n = child("identifier-token")
    return select.ast(["array-pattern", "assignment-pattern", "rest-element"]).has(child("identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm9():
    n = child("identifier-token")
    return select.ast("property").has(parent("object-pattern"), field("value", "identifier", static_name = RESTRICTED, binding_access = "declaration").has(n)).emit(n)

def arm10():
    x = field("id", "identifier")
    n = child("identifier-token")
    return select.ast("variable-declarator").has(x.has(n), field("init")).has(x.static_name.is_("undefined")).emit(n)

def arm11():
    n = field("argument", "identifier", static_name = "undefined")
    return select.ast("rest-element").has(parent(["function-declaration", "function-expression", "arrow-function-expression"]), n).emit(n)

def arm12():
    x = field("id", "identifier")
    n = child("identifier-token")
    return select.ast("variable-declarator").has(x.has(n)).has(x.static_name.is_("undefined"), x.binding_writes.is_(gt(0))).emit(n)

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
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
    ],
    suppress = suppress(["no-shadow-restricted-names"]),
)
