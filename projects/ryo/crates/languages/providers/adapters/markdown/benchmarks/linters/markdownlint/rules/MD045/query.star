load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    img = select.ast("image")
    return img.has(img.string_decoded.matches(r"^\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["MD045", "no-alt-text"]),
)
