load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = parent("function")
    return select.ast("number-token").has(f).no(prior(["number-token", "percentage-token", "dimension-token", "ident-token"])).has(f.static_name.matches(r"(?i)^(?:hsl|hsla|hwb)$"))

def arm1():
    f = parent("function")
    return select.ast("number-token").has(f, prior(["number-token", "percentage-token", "dimension-token"]).has(prior(["number-token", "percentage-token", "dimension-token"]).no(prior(["number-token", "percentage-token", "dimension-token"])))).has(f.static_name.matches(r"(?i)^(?:lch|oklch)$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["hue-degree-notation"]),
)
