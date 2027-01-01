load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    t = select.ast("inline-code-span", matches = r"^`+[ \t]+.*[^` \t]`+$", capture = r"^(`+[ \t]+)")
    return t.has(t.text.matches(not_(r"^`+[ \t]+`+$")))

def arm1():
    t = select.ast("inline-code-span", matches = r"^`+[^` \t].*[ \t]+`+$", capture = r"([ \t]+`+)$")
    return t.has(t.text.matches(not_(r"^`+[ \t]+`+$")))

def arm2():
    t = select.ast("inline-code-span", matches = r"^`+[ \t]{2,}[^` \t]", capture = r"^(`+[ \t]{2,})")
    return t.has(t.text.matches(not_(r"^`+[ \t]+`+$")))

def arm3():
    t = select.ast("inline-code-span", matches = r"[^` \t][ \t]{2,}`+$", capture = r"([ \t]{2,}`+)$")
    return t.has(t.text.matches(not_(r"^`+[ \t]+`+$")))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["MD038", "no-space-in-code"]),
)
