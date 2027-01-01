load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "binary-expression", op = ["==", "===", "!=", "!=="])
    return select.ast("binary-expression", op = ["==", "===", "!=", "!=="]).has(n).no(child("punctuator", text = "("), ancestor("binary-expression", op = ["==", "===", "!=", "!=="]).no(contains(["arrow-function-expression", "function-expression"]), child("punctuator", text = "("))).emit(n)

def arm1():
    n = field("left", "binary-expression", op = ["<", "<=", ">", ">="])
    return select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(n).no(child("punctuator", text = "("), ancestor("binary-expression", op = ["<", "<=", ">", ">="]).no(contains(["arrow-function-expression", "function-expression"]), child("punctuator", text = "("))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["bad-comparison-sequence"]),
)
