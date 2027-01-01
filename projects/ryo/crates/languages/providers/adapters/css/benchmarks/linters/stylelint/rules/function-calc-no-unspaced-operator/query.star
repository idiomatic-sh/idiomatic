load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prev(["dimension-token", "number-token", "percentage-token", "ident-token"]))

def arm1():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prev(["function", "simple-block"]))

def arm2():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["dimension-token", "number-token", "percentage-token", "ident-token"]), next(["dimension-token", "number-token", "percentage-token", "ident-token"]))

def arm3():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["dimension-token", "number-token", "percentage-token", "ident-token"]), next(["function", "simple-block"]))

def arm4():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["function", "simple-block"]), next(["dimension-token", "number-token", "percentage-token", "ident-token"]))

def arm5():
    f = ancestor("function")
    return select.ast("delim-token", text = ["+", "-"]).has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["function", "simple-block"]), next(["function", "simple-block"]))

def arm6(branch):
    num = select.ast(["dimension-token", "number-token", "percentage-token"])
    f = ancestor("function")
    base = num.has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["dimension-token", "number-token", "percentage-token", "ident-token"])).no(prev("delim-token"), prev("comma-token"), prev("whitespace-token").has(prev("delim-token")), prev("whitespace-token").has(prev("comma-token")))
    if branch == 0:
        return base.has(num.text.starts_with("+"))
    else:
        return base.has(num.text.starts_with("-"))

def arm7(branch):
    num = select.ast(["dimension-token", "number-token", "percentage-token"])
    f = ancestor("function")
    base = num.has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$")), prior(["function", "simple-block"])).no(prev("delim-token"), prev("comma-token"), prev("whitespace-token").has(prev("delim-token")), prev("whitespace-token").has(prev("comma-token")))
    if branch == 0:
        return base.has(num.text.starts_with("+"))
    else:
        return base.has(num.text.starts_with("-"))

def arm8():
    dim = select.ast("dimension-token")
    f = ancestor("function")
    return dim.has(f.has(f.static_name.matches(r"(?i)^(?:abs|acos|asin|atan|atan2|calc|calc-size|clamp|cos|exp|hypot|log|max|min|mod|pow|random|rem|round|sign|sin|sqrt|tan)$"))).has(dim.numeric_suffix.matches(r"-(?:$|[0-9.])"))

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()] + [arm6(branch) for branch in range(2)] + [arm7(branch) for branch in range(2)] + [arm8()],
    suppress = suppress(["function-calc-no-unspaced-operator"]),
)
