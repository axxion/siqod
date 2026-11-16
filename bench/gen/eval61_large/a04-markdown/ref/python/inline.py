def escape(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def render(s):
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c == "`":
            j = s.find("`", i + 1)
            if j > i + 1:
                out.append("<code>%s</code>" % escape(s[i + 1:j]))
                i = j + 1
                continue
        if s.startswith("**", i):
            j = s.find("**", i + 2)
            if j > i + 2:
                out.append("<strong>%s</strong>" % render(s[i + 2:j]))
                i = j + 2
                continue
        if c == "*":
            j = s.find("*", i + 1)
            if j > i + 1:
                out.append("<em>%s</em>" % render(s[i + 1:j]))
                i = j + 1
                continue
        if c == "[":
            close = s.find("]", i + 1)
            if close > i and s.startswith("(", close + 1):
                end = s.find(")", close + 2)
                if end > close:
                    out.append('<a href="%s">%s</a>' % (escape(s[close + 2:end]), render(s[i + 1:close])))
                    i = end + 1
                    continue
        out.append(escape(c))
        i += 1
    return "".join(out)
