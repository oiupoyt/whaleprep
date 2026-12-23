"""Reduce the source's HTML to the few tags the site shows. bank::rich in src/bank.rs checks again on the way out."""
import html
import re

from fix_math import fix_field

ALLOWED = {"br", "p", "sup", "sub", "b", "strong", "i", "em", "u",
           "ol", "ul", "li", "table", "tbody", "thead", "tr", "th", "td",
           "span", "h3"}


def sanitize(raw: str) -> str:
    """Strip to safe HTML. Unescape entities first so &lt; renders as <. KaTeX
    handles $$..$$ at render time; nothing else needs dollar-escaping."""
    if not raw:
        return ""
    text = html.unescape(str(raw))

    # Drop whole <picture>/<source>/<style> blocks (responsive image variants).
    text = re.sub(r"<picture.*?</picture>", "", text, flags=re.S | re.I)
    text = re.sub(r"<source[^>]*>", "", text, flags=re.I)
    text = re.sub(r"<style.*?</style>", "", text, flags=re.S | re.I)
    text = re.sub(r"<colgroup.*?</colgroup>", "", text, flags=re.S | re.I)
    text = re.sub(r"</?(?:col|colgroup)[^>]*>", "", text, flags=re.I)

    # Keep only allowlisted tags, drop all attributes.
    def tag(m):
        closing, name = m.group(1), m.group(2).lower()
        if name in ALLOWED:
            return f"<{closing}{name}>"
        return ""

    text = re.sub(r"<(/?)([a-zA-Z][a-zA-Z0-9]*)(\s[^>]*)?>", tag, text)
    # Collapse whitespace runs but keep single spaces inside math.
    text = re.sub(r"[ \t\xa0]+", " ", text)
    text = re.sub(r"\n\s*\n+", "\n", text)
    text = text.strip()
    return fix_field(text)
