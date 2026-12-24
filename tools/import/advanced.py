"""JEE Advanced questions from JEEBench: text with $ maths and options inside it, turned into the bank's form."""
import html
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent / "advanced"
FIRST_ID = 20001  # a question's id is this plus its place in the dataset, so it never changes
UNIT_STEP = 1000  # an Advanced unit's id is this plus the Main unit's
VECTORS = {"id": 61, "subject": "Maths", "name": "Vector Algebra", "ord": 61, "grade": 12}
KINDS = {"MCQ": "MCQ", "MCQ(multiple)": "MULTI", "Integer": "NUM", "Numeric": "NUM"}
MATHS = re.compile(r"\$\$(.+?)\$\$|\\\[(.+?)\\\]|(?<!\\)\$(.+?)(?<!\\)\$|(\\begin\{(aligned|gathered|array|cases)\}.+?\\end\{\5\})", re.S)
OPTION = re.compile(r"(?:^|(?<=\s))[(\[]([A-D])[)\]](?=\s|\$|\\|$)")


def split(text):
    """(stem, options). The options are the last run of A, B, C, D in the text."""
    text = re.sub(r"\$\[\\mathrm\{([A-D])\}\](?:\s*\\quad)?", r"[\1] $", text)  # [A] written as maths
    # Letters at the start of a line come first: "(C)" can also be coke in the middle of one.
    marks = [m for m in OPTION.finditer(text) if not text[:m.start()].rpartition("\n")[2].strip()]
    if [m[1] for m in marks[-4:]] != list("ABCD"): marks = list(OPTION.finditer(text))
    for i in range(len(marks) - 4, -1, -1):
        four = marks[i:i + 4]
        if [m[1] for m in four] == list("ABCD"):
            ends = [m.start() for m in four[1:]] + [len(text)]
            return text[:four[0].start()].strip(), [text[m.end():end].strip() for m, end in zip(four, ends)]
    return text.strip(), []


def _words(text):
    text = html.escape(re.sub(r"\\%", "%", text), quote=False)
    text = re.sub(r"\\textbf\s*\{([^{}]*)\}", r"<b>\1</b>", text)
    return re.sub(r"\\(?:hspace|vspace)\*?\{[^{}]*\}|\\(?:begin|end)\{center\}", " ", text)


def _table(body):
    rows = []
    for row in re.split(r"\\\\(?![^$]*\\end\{array\})", re.sub(r"\\hline|\\cline\s*\{[^}]*\}", "", body)):
        if not row.strip(): continue
        cells = []
        for cell in row.split("\ue010"):
            wide = re.fullmatch(r"\s*\\multicolumn\{(\d)\}\{[^}]*\}\{(.*)\}\s*", cell, re.S)
            cells.append((int(wide[1]) if wide else 1, (wide[2] if wide else cell).strip()))
        rows.append(cells)
    tag = lambda n: "th" if n == 0 else "td"
    return "<table>" + "".join("<tr>" + "".join(f"<{tag(n)}{f' colspan={span}' if span > 1 else ''}>{text}</{tag(n)}>" for span, text in row) + "</tr>" for n, row in enumerate(rows)) + "</table>"


def rich(text, inline=False):
    """HTML with \\( \\) and $$ $$ maths."""
    maths = []

    def keep(m):
        body = re.sub(r"\n\s*\n", "\n", next(g for g in m.groups()[:4] if g is not None).strip())
        big = m[3] is None
        maths.append(f"$${body}$$" if big else f"\\({body}\\)")
        return f"\ue002{len(maths) - 1}\ue003"

    tables = []

    def table(m):
        tables.append(m[1])
        return f"\n\n\ue004{len(tables) - 1}\ue005\n\n"

    text = MATHS.sub(keep, text)
    text = re.sub(r"\\begin\{tabular\}\s*\{[^}]*\}(.*?)\\end\{tabular\}", table, text, flags=re.S)
    # Lists to match have one item on each line; other line ends only wrap the text.
    text = re.sub(r"(?<!\n)\n(?=\((?:I{1,3}|IV|V|[P-T]|[1-5]|i{1,3}|iv|v)\)|List\W|LIST\W)", "\ue006", text)
    parts = [re.sub(r"\s*\n\s*", " ", _words(p)).strip(" \ue006").replace("\ue006", "<br>") for p in re.split(r"\n\s*\n", text)]
    out = " <br>".join(p for p in parts if p) if inline else "".join(p if p.startswith("\ue004") else f"<p>{p}</p>" for p in parts if p)

    def draw(m):
        body = re.sub(r"\{(\ue002\d+\ue003)\}", r"\1", tables[int(m[1])])
        return _table(_words(re.sub(r"(?<!\\)&", "\ue010", body)))

    out = re.sub("\ue004(\\d+)\ue005", draw, out)
    return re.sub("\ue002(\\d+)\ue003", lambda m: re.sub(r"<(?!\s)", "< ", maths[int(m[1])]), out)


def questions(units_by_id):
    """Rows for the units, topics and questions tables."""
    data = json.loads((HERE / "dataset.json").read_text())
    unit_of = {int(n): unit for n, unit in json.loads((HERE / "units.json").read_text()).items()}
    skip = {int(n) for n in json.loads((HERE / "skip.json").read_text())}
    fixes = json.loads((HERE / "fixes.json").read_text())
    known = units_by_id | {VECTORS["id"]: VECTORS}
    rows = []
    for n, q in enumerate(data):
        if n in skip: continue
        text, kind = q["question"], KINDS[q["type"]]
        for old, new in fixes.get(str(n), []):
            if old not in text: raise ValueError(f"advanced question {n}: nothing to fix, {old!r}")
            text = text.replace(old, new)
        stem, options = split(text) if kind != "NUM" else (text, [])
        if kind != "NUM" and len(options) != 4: raise ValueError(f"advanced question {n}: options not found")
        year, paper = re.fullmatch(r"JEE Adv (\d{4}) Paper (\d)", q["description"]).groups()
        gold = q["gold"].strip()
        rows.append({"id": FIRST_ID + n, "source_id": f"jeebench-{n}", "unit": unit_of[n], "kind": kind, "stem": rich(stem),
                     "options": [rich(o, inline=True) for o in options], "answer": "".join(sorted(gold)) if kind != "NUM" else f"{float(gold):g}" if "." in gold else gold,
                     "year": int(year), "label": f"JEE Advanced {year}, Paper {paper}"})
    used = sorted({r["unit"] for r in rows})
    return [known[u] for u in used], rows
