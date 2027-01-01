load("markdown/vale/directives.star", "suppress")

QUERY = query(
    [
        select.ast("text-span", capture = r"((?i)\btoggle) (?:the|a|an|it|this|that|on|off)\b"),
        select.ast("text-span", capture = r"((?i)\b(?:hamburger (?:icon|menu|button)s?|zipp(?:y|ies)|navigation (?:bar|pane|panel|window)s?|menu items?)\b)"),
    ],
    suppress = suppress(["Google.UIElements"]),
)
