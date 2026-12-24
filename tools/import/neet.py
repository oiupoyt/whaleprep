"""NEET questions from dipikakhullar/neet: English, text only, and only where the answer was confirmed."""
import json
import re
from pathlib import Path

from advanced import rich

HERE = Path(__file__).resolve().parent / "neet"
FIRST_ID = 30001  # a question's id is this plus its place in the dataset, so it never changes
UNIT_STEP = 2000  # a NEET unit's id is this plus its number in units.json
REMOVED = range(42, 50)  # Chemistry chapters no longer in the syllabus, from States of Matter to Everyday Life
BIOLOGY = ["Diversity in Living World", "Structural Organisation in Animals and Plants", "Cell Structure and Function", "Plant Physiology", "Human Physiology",
           "Reproduction", "Genetics and Evolution", "Biology and Human Welfare", "Biotechnology and Its Applications", "Ecology and Environment"]
BIOLOGY_UNITS = [{"id": 101 + n, "subject": "Biology", "name": name, "ord": 101 + n, "grade": 11 if n < 5 else 12} for n, name in enumerate(BIOLOGY)]


def text(raw, inline=False):
    """The bank's form. The dataset doubles most backslashes and writes maths as \\( \\)."""
    if re.search(r"\\\\[a-zA-Z(\[{%,;!]", raw): raw = raw.replace("\\\\", "\\")
    raw = re.sub(r"\\n(?=\\n|\\|[^a-zA-Z]|[A-Z]|[a-z][.)]|$)", "\n", raw)  # line ends spelled out
    # A cell can hold a table of its own, only to wrap its text.
    cell = re.compile(r"\\begin\{tabular\}(?:\[\w\])?\s*\{[lcr]\}((?:(?!\\begin\{tabular\}).)*?)\\end\{tabular\}", re.S)
    while cell.search(raw): raw = cell.sub(lambda m: re.sub(r"\s*\\\\\s*", " ", m[1]).strip(), raw)
    raw = re.sub(r"\\\\\s*(?=\\hline)", r"\\\\ ", raw)
    raw = re.sub(r"\\\((.+?)\\\)", lambda m: f"${m[1].strip()}$", raw, flags=re.S)
    if not inline: raw = re.sub(r"\n+\s*(?=\(?(?:[A-E]|[a-e]|[IVX]+|[ivx]+|[P-S]|[1-5])[.)]\s)", "\ue006", raw)  # one list item on each line
    return rich(raw.strip(), inline)


def questions(units_by_id):
    """Rows for the units, topics and questions tables."""
    data = json.loads((HERE / "dataset.json").read_text())
    keep = {int(n): row for n, row in json.loads((HERE / "keep.json").read_text()).items()}  # number to [answer, unit]
    fixes = json.loads((HERE / "fixes.json").read_text())
    known = units_by_id | {u["id"]: u for u in BIOLOGY_UNITS}
    rows = []
    for n, (answer, unit) in keep.items():
        q, year = data[n], int(data[n]["file_name"][5:9])
        parts = [q["question"], *q["options"]]
        for old, new in fixes.get(str(n), []):
            if not any(old in p for p in parts): raise ValueError(f"NEET question {n}: nothing to fix, {old!r}")
            parts = [p.replace(old, new) for p in parts]
        rows.append({"id": FIRST_ID + n, "source_id": f"neet-{n}", "unit": unit, "kind": "MCQ", "stem": text(parts[0]),
                     "options": [text(p, inline=True) for p in parts[1:]], "answer": answer, "year": year, "label": f"NEET {year}", "in_syllabus": int(unit not in REMOVED)})
    used = sorted({r["unit"] for r in rows})
    return [known[u] for u in used], sorted(rows, key=lambda r: r["id"])
