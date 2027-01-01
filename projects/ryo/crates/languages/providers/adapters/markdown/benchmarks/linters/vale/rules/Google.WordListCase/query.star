load("markdown/vale/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", capture = r"((?i)\b(?:(?:api console|dev|developer) key|cell ?phone|smart ?phone|(?:dev|developer|apis) console|e-?mail|file ?path|path ?name|kill|terminate|abort|oauth(?: ?2(?:\.0)?)?|ok(?:ay)?|wifi|3-d|google (?:i-o|io)|tap (?:&|and) hold|un(?:check|select)|above|account name|action bar|admin|a\.k\.a|aka|application|autoupdate|cellular data|cellular network|chapter|check box|click on|content type|curated roles|data are|disabled?|ephemeral ip address|fewer data|file name|firewalls|functionality|grayed-out|in order to|ingest|long press|network ip address|omnibox|open-source|overview screen|regex|sign into|(?:single )?sign-?on|static ip address|stylesheet|synch|tablename|tablet|touch(?: ?(?:&|and) hold)?)\b|\.+apk\b)")
    return t.has(t.text.is_(not_(["email", "OK", "okay"])), t.text.matches(not_(r"(?i)^(?:oauth 2\.0|single sign-?on|touch ?(?:&|and) hold)$")))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.WordListCase"]),
)
