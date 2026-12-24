#!/usr/bin/env python3
"""Build bank.db from the original question file.

Usage: build_bank.py [--source FILE] [--out bank.db] [--strict-figures]

Everything dropped, repaired or unusable is listed in <out>.log.json.
"""
import argparse
import hashlib
import html
import json
import os
import re
import sqlite3
import sys
from collections import Counter, defaultdict
from pathlib import Path

import advanced
import neet
from fix_math import fix_matrix, fix_tex_isms
from load import SOURCE, parse_title, read_source
from nta_figures import read_list, uses
from sanitize import sanitize

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
FIGURES = ROOT / "static/qimg"
UNITS = HERE / "units.json"
RULES = HERE / "rules.json"
IDS = HERE / "ids.json"
BAD_FIGURES = HERE / "bad_figures.txt"
DISPUTED = HERE / "disputed.json"  # marked questions whose own solution or NTA's final key rejects the answer
OPTION_NAMES = HERE / "option_names.json"  # solutions that name an option by its place before the source shuffled them
NUMERIC = HERE / "numeric_answers.json"
ROUND_OFF = HERE / "round_off.json"  # whole-number answers that are rounded, in questions that do not say so
ROUND_OFF_TEXT = "<p>(Round off to the nearest whole number.)</p>"

SUBJECTS = {"Physics": "Physics", "Chemistry": "Chemistry", "Mathematics": "Maths"}
RANK = {"Physics": 0, "Chemistry": 1, "Maths": 2}
LETTER = {"1": "A", "2": "B", "3": "C", "4": "D"}  # one question numbers its options
MIN_MARKABLE = 0.8
FIRST_ADVANCED_TOPIC = 100000  # far from the ids Main topics get
FIRST_NEET_TOPIC = 200000
SHOW_SOURCE_FIGURES = False  # True shows the source's undamaged figures again where NTA's papers have no replacement

SCHEMA = """
CREATE TABLE units(id INTEGER PRIMARY KEY, subject TEXT NOT NULL CHECK(subject IN('Physics','Chemistry','Maths','Biology')), name TEXT NOT NULL, ord INTEGER NOT NULL, grade INTEGER NOT NULL CHECK(grade IN(11,12)), exam TEXT NOT NULL DEFAULT 'main' CHECK(exam IN('main','advanced','neet')), UNIQUE(exam,subject,name));
CREATE TABLE topics(id INTEGER PRIMARY KEY, unit_id INTEGER NOT NULL REFERENCES units(id), name TEXT NOT NULL, UNIQUE(unit_id,name));
CREATE TABLE papers(id INTEGER PRIMARY KEY, title TEXT UNIQUE NOT NULL, date TEXT NOT NULL, shift INTEGER NOT NULL, year INTEGER NOT NULL, minutes INTEGER NOT NULL, expected INTEGER NOT NULL, rules TEXT NOT NULL, published INTEGER NOT NULL DEFAULT 0);
CREATE TABLE questions(id INTEGER PRIMARY KEY, source_id TEXT UNIQUE NOT NULL, topic_id INTEGER NOT NULL REFERENCES topics(id), paper_id INTEGER REFERENCES papers(id), paper_ord INTEGER, kind TEXT NOT NULL CHECK(kind IN('MCQ','NUM','MULTI')), stem TEXT NOT NULL, options TEXT NOT NULL DEFAULT '[]', answer TEXT, solution TEXT NOT NULL, difficulty TEXT NOT NULL, year INTEGER NOT NULL, in_syllabus INTEGER NOT NULL, source_label TEXT);
CREATE INDEX q_topic ON questions(topic_id); CREATE INDEX q_paper ON questions(paper_id,paper_ord);
"""


class BuildError(Exception): ...


# Text

# Solutions whose markup was mangled before it reached the source file.
REPAIRS = {
    "pTriHBV8FwZPwKpL": [(r"<br=[^<]*=\"\"[^<]*<br=\"\">", lambda m: "<br>" + m[0][3:-len('<br="">')].replace('=""', "") + "<br>")],
    "UerCkxqwxx08Smvfk0RMh": [(r"<br\.\$\$.*?<br=\"\">", r"<br>$$ \\Rightarrow $$ a $$=$$ 7, $$-$$ $${{17} \\over 2}$$<br>")],
    "XTxcDJGWpMyOANNI": [(r"<br \$\$=.*?<br=\"\">", "<br>")],  # the line is beyond recovery; the next one restates it
    "YOHWYHPs42eHgxmoAW7k9k2k5hhd3jm": [(r"Q<subh>", "Q<sub>H</sub>")],
    "YgHkasDCKsJtSxFH": [(r"<po>", "<p>")],
    "1t1lV3VVbYNVWnJEu8jgy2xukf49l5v7": [(r'<b \$\$\$\$\\beta="-".*?<br="">', r"<br>$$\\beta = - {1 \\over 3}$$<br>")],
    # misprints found by comparing with NTA's own papers
    "NGdiQX4MhPGe9ikRQC7k9k2k5itcig0": [(r"places(?=<br>)", r"planes"), (r"= b(?=<br>)", r"= $$\\beta$$")],
    "m6t9xt54": [(r"(T_1\$+ to \$+T_)\\gamma", r"\1{2}")],
    "1l6f0troy": [(r"(\\ldots\s*\.*\s*\.*\s*)(?=f\(99\))", r"\\ldots \\geq ")],
    "1krw6rahd": [(r"refractive index\s*$", r"refractive index, the value of A is :")],
    "7LjqYLBFSIq2nWK5cW1kls4jij6": [(r"towards the lower", r"towards the tower")],
    "IedRVvf4ePGbKxJOmkjgy2xukeu3qoi4": [(r"of the are", r"of the waves are")],
    "7cFUZoeafMOtnxiXOLjgy2xukez7017n": [(r"\(a (?=\$\$\\ne)", r"(a<sub>1</sub> ")],
    "3NBa8Gu3laVRzWIBoOjgy2xukfurbxh6": [(r"inequality :\s*\{z[^}]*\}", r"inequality :")],
    "gafN2KKWlOo1S7JqAljgy2xukf3lsk6i": [(r"the p-bonding", r"the $$\\pi$$-bonding"), (r"ion in purple", r"ion is purple")],
    "1l5w325pc": [(r"\{\{\{Q_1\}\} \\over \{\{Q_2\}\}\}", r"{{{Q_1}} \\over 2}")],
    # formulas that lost a mark, or whose "_" became a tag
    "1p4U7IKhG25B9jE6nSjgy2xukfakf6tf": [(r"=\$\$ \$\$ Y<sub>1", "=$$ Y<sub>1")],
    "8XBpeSuAbU3N3i9RH5jgy2xukf0x1fao": [(r"\$\$\$\$<br><br>=", "$$<br><br>$$=")],
    "m9ghxm2m": [(r"=4</p>\s*<p>\$\$So", "=4$$</p>\n<p>So")],
    "lvc5838s": [(r"\\\(v_\{avg\} = ", "$$v_{avg} = ")],
    "m09Dh9Fy3uo4ADUI": [(r"1 \\<br>3", r"1 \\over 3")],
    "1krub3sh2": [(r"\(1\) \$ \(2\)", "(1) (2)"), (r"\^2\}\$ = 4", "^2}$$ = 4")],
    "1lguyv1k7": [(r"([Pf])</em>", r"\1_"), (r"([Pf])\\text\{", r"\1_\\text{")],
    "1lh2zrxuq": [(r"</em>(?=\{)", "_")],
    "1lh31ibiq": [(r"</em>(?=\{)", "_")],
    "1lgoxwkg1": [(r"</em>(?=\{)", "_")],
    "Vs7hwvcmskHCHu42F9jgy2xukg4m6vst": [(r'<td class="tg-baqh" 11<="" td="">', "<td>")],
}

NAMES = "br|p|sup|sub|b|strong|i|em|u|ol|ul|li|table|tbody|thead|tr|th|td|span|div|blockquote|pre|code|hr|h[1-6]"
ATTRIBUTES = r"""(?:\s+[\w:-]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'<>]+))*"""
REAL_TAG = re.compile(rf"</?(?:{NAMES}){ATTRIBUTES}\s*/?>", re.I)
IMG = re.compile(r"<img\b[^>]*>", re.I)
# "3/2" set as a raised and a lowered box, and a double arrow built from two single ones. fix_math.py drops the boxes.
FRACTION = re.compile(r"\\raise[\d.]+ex\\hbox\{\$\\scriptstyle\s*([^$]*)\$\}\s*\\kern-[\d.]+em/\\kern-[\d.]+em\s*"
                      r"\\lower[\d.]+ex\\hbox\{\$\\scriptstyle\s*([^$]*)\$\}")
ARROWS = re.compile(r"\\mathbin\{\\lower\.3ex\\hbox\{\$\\buildrel\\textstyle\\rightarrow\\over\s*"
                    r"\{\\smash\{\\leftarrow\}\\vphantom\{_\{\\vbox to\.5ex\{\\vss\}\}\}\}\$\}\}")
THIN_SPACE = "\ue004"
FIGURE_TOKEN = re.compile("\ue000(\\d+)\ue001")
MATHS_TOKEN = re.compile("\ue002(\\d+)\ue003")
LINE_BREAKS = re.compile(r"\s*(?:<br\s*/?>\s*)+", re.I)


def bad_figures():
    return {line for line in BAD_FIGURES.read_text().splitlines() if line and not line.startswith("#")}


def local_figures():
    return {p.stem: p.name for p in FIGURES.iterdir() if p.is_file()}


def _find_figure(tag, qid, figures):
    """(file name or None, address). Figures are saved under the hash of their original address."""
    addresses = [html.unescape(u) for u in re.findall(r'\b(?:data-orsrc|src)\s*=\s*"([^"]+)"', tag)]
    if not addresses: raise BuildError(f"{qid}: image without an address: {tag[:120]}")
    for address in addresses:
        name = f"{qid[:24]}-{hashlib.sha1(address.encode()).hexdigest()[:16]}"
        if name in figures: return figures[name], address
    return None, addresses[-1]


def _spell_out(text):
    text = FRACTION.sub(r"{\1}/{\2}", text)
    text = ARROWS.sub(r"\\rightleftharpoons ", text)
    text = re.sub(r"\\tag\{([^{}]*)\}", r"\\quad (\1)", text)
    left = re.search(r"\\(?:raise|lower|hbox|vbox)", text)
    if left: raise BuildError(f"TeX box that would be dropped: {text[max(0, left.start() - 40):left.end() + 60]!r}")
    return text


def _lift_maths(text):
    """(text with tokens, maths). Pairs $$ with $$ and $ with $ in order, or returns the text untouched
    when they do not pair, which leaves it to the guesses in fix_math.py."""
    maths, out, end, opened = [], [], 0, None
    for m in re.finditer(r"\$\$|\$", text):
        if opened is None:
            out.append(text[end:m.start()])
            opened, end = m[0], m.end()
            continue
        if opened == "$$" and m[0] == "$": continue  # as in \\text{$x$}
        body = LINE_BREAKS.sub(" ", text[end:m.start()])
        if REAL_TAG.search(body): return text, []
        end = m.end()
        if opened == m[0]: opened = None  # otherwise "$a$$b$": one closes, the next opens
        body = fix_matrix(fix_tex_isms(body.replace(r"\,", THIN_SPACE))).replace(THIN_SPACE, r"\,").replace("\xa0", " ").strip()
        if body.endswith("\\"): body += " "  # a trailing "\\ " is a space in TeX
        if body:
            out.append(f"\ue002{len(maths)}\ue003")
            body = re.sub(r"<(?!\s)", "< ", body)
            body = re.sub(r"_{3,}", lambda blank: r"\_" * len(blank[0]), body)
            maths.append(f"$${body}$$" if "\n" in body or "\\begin{" in body else f"\\({body}\\)")
    if opened: return text, []
    return "".join(out) + text[end:], maths


def clean(raw, qid, figures, bad=frozenset(), withheld=False, restored=None):
    """Safe HTML with local figures, and [("missing", address), ("damaged", file) or ("withheld", file)] for the
    unusable ones. `restored` names NTA's pictures that replace the text's figures, in order."""
    text = html.unescape(raw or "")
    for pattern, new in REPAIRS.get(qid, []):
        text = re.sub(pattern, new, text, flags=re.S)
    text = _spell_out(text)
    unusable, kept = [], []
    if restored and len(IMG.findall(text)) != len(restored):
        raise BuildError(f"{qid}: {len(IMG.findall(text))} figures in the text, {len(restored)} from NTA")

    def figure(m):
        if restored:
            kept.append(f"nta/{restored[len(kept)]}")
            return f"\ue000{len(kept) - 1}\ue001"
        file, address = _find_figure(m[0], qid, figures)
        if file is None: unusable.append(("missing", address))
        elif file in bad: unusable.append(("damaged", file))
        elif withheld: unusable.append(("withheld", file))
        else:
            kept.append(file)
            return f"\ue000{len(kept) - 1}\ue001"
        return " Figure not available "

    text = IMG.sub(figure, text)
    text = re.sub(r"<style.*?</style>|<colgroup.*?</colgroup>|<!--.*?-->|</?(?:picture|source|col)\b[^>]*>|<\?p>", "", text, flags=re.S | re.I)
    text = re.sub(r"</?b<br>", "<br>", text)
    text = re.sub(rf"<(/?)({NAMES})(?=<)", r"<\1\2>", text, flags=re.I)  # "<p<strong>" lost its ">"

    text, maths = _lift_maths(text)

    def tag(m):
        t = m[0]
        if REAL_TAG.fullmatch(t):
            name = re.match(r"</?(\w+)", t)[1].lower()
            closing = t.startswith("</")
            if name == "hr": return "<br>"
            if name in ("div", "blockquote", "pre"): return "</p>" if closing else "<p>"
            if re.fullmatch(r"h[1-6]", name): return "</strong></p>" if closing else "<p><strong>"
            if name == "code": return ""
            return f"</{name}>" if closing else f"<{name}>"
        return "" if t.startswith("</") else "< " + t[1:]

    # A "<" that opens no real tag is a less-than sign. The space keeps every later reader from taking it for one.
    text = re.sub(rf"</?(?:{NAMES}){ATTRIBUTES}\s*/?>|</[^<>]*>|<(?!\s)", tag, text, flags=re.I)
    text = MATHS_TOKEN.sub(lambda m: maths[int(m[1])], sanitize(text))
    return FIGURE_TOKEN.sub(lambda m: f'<img src="/static/qimg/{kept[int(m[1])]}" alt="Figure">', text), unusable


# Mapping and answers

def _load_units():
    doc = json.loads(UNITS.read_text())
    where = {}
    for unit in doc["units"]:
        for topic, keys in unit["topics"].items():
            for key in keys:
                if (unit["subject"], key) in where: raise BuildError(f"mapped twice: {unit['subject']} {key}")
                where[unit["subject"], key] = (unit, topic)
    return doc["units"], where, doc["questions"]


_UNITS, _WHERE, _MOVED = _load_units()
_DISPUTED = json.loads(DISPUTED.read_text())


def place(q):
    """(unit, topic name, in_syllabus) for a source question."""
    key = _MOVED.get(q["question_id"]) or f"{q['chapter']}/{q['topic']}"
    try:
        unit, topic = _WHERE[SUBJECTS[q["parent_subject"]], key]
    except KeyError:
        raise BuildError(f"no unit for {q['parent_subject']} {key} ({q['question_id']})") from None
    return unit, topic, int(not (q["isOutOfSyllabus"] or unit["removed"]))


def answer(q, readable, numeric):
    """The answer to mark against, or None when the question must not be marked."""
    if not readable or q["question_id"] in _DISPUTED: return None
    if q["type"] == "mcq":
        right = q["correct_options"][0]
        return LETTER.get(right, right)
    found = numeric.get(q["question_id"], {})
    return found["value"] if found.get("status") == "agreed" and not q["isBonus"] else None


def _drop_option_name(sid, solution, edits, log):
    """Correct the reviewed words that name a different option from the marked one."""
    for find, put in edits.get(sid, {}).get("changes", []):
        if solution.count(find) != 1: raise BuildError(f"{sid}: {find!r} is not in the solution exactly once")
        log.append({"source_id": sid, "removed": find, "put": put})
        solution = solution.replace(find, put)
    return solution


def _allot(known, keys):
    """Give new keys ids above every id ever used. Known keys keep theirs."""
    top = max(known.values(), default=0)
    for key in keys:
        if key not in known:
            top += 1
            known[key] = top


# Build

def _drop_reason(q):
    if q["type"] == "mcqm": return "more than one answer"
    if q["type"] == "mcq" and not q["correct_options"]: return "no answer (dropped by NTA)"
    return None


def add_exam(con, source, exam, first_topic):
    """The questions of another exam, in units of their own so that nothing about JEE Main changes."""
    units, rows = source.questions({u["id"]: u for u in _UNITS})
    step = source.UNIT_STEP
    con.executemany("INSERT INTO units VALUES(?,?,?,?,?,?)", [(u["id"] + step, u["subject"], u["name"], u["ord"], u["grade"], exam) for u in units])
    con.executemany("INSERT INTO topics VALUES(?,?,?)", [(first_topic + u["id"], u["id"] + step, u["name"]) for u in units])
    con.executemany("INSERT INTO questions(id,source_id,topic_id,kind,stem,options,answer,solution,difficulty,year,in_syllabus,source_label) VALUES(?,?,?,?,?,?,?,'',?,?,?,?)", [
        (q["id"], q["source_id"], first_topic + q["unit"], q["kind"], q["stem"], json.dumps(q["options"], ensure_ascii=False), q["answer"],
         "Hard" if exam == "advanced" else "Medium", q["year"], q.get("in_syllabus", 1), q["label"]) for q in rows])


def add_exams(con):
    add_exam(con, advanced, "advanced", FIRST_ADVANCED_TOPIC)
    add_exam(con, neet, "neet", FIRST_NEET_TOPIC)


def build(source, out, ids_path=IDS, numeric=None, strict_figures=False):
    """Write the bank to `out`, record new ids in `ids_path`, and return the log."""
    out, ids_path = Path(out), Path(ids_path)
    if numeric is None: numeric = json.loads(NUMERIC.read_text()) if NUMERIC.exists() else {}
    rules = json.loads(RULES.read_text())
    figures, bad = local_figures(), bad_figures()
    from_nta = read_list()["questions"]
    lost = [cut["file"] for r in from_nta.values() for _, cut in uses(r) if not (FIGURES / "nta" / cut["file"]).is_file()]
    if lost: raise BuildError(f"{len(lost)} figures are not in {FIGURES / 'nta'}, such as {lost[0]}")
    numeric = numeric | {sid: {"value": r["answer"], "status": "agreed"} for sid, r in from_nta.items()}
    log = {"dropped": [], "bad_figures": [], "repaired": [], "option_names_removed": [], "disputed": _DISPUTED, "numerical_notes": [], "round_off_added": [], "difficulty_assumed": [], "dropped_by_nta_numerical": []}

    edits = json.loads(OPTION_NAMES.read_text())["edits"]
    round_off = json.loads(ROUND_OFF.read_text())["add"]
    rows, papers = [], defaultdict(list)
    for index, q in enumerate(source):
        sid, title = q["question_id"], q["paperTitle"]
        reason = _drop_reason(q)
        if reason:
            log["dropped"].append({"source_id": sid, "paper": title, "reason": reason})
            continue
        kind = {"mcq": "MCQ", "integer": "NUM"}[q["type"]]
        unit, topic, in_syllabus = place(q)
        fields = [("stem", q["question"]), ("solution", q["explanation"])]
        if kind == "MCQ": fields += [(f"option {'ABCD'[i]}", o["content"]) for i, o in enumerate(q["options"])]
        texts, readable, pictures = {}, True, defaultdict(list)
        for place_, cut in uses(from_nta[sid]) if sid in from_nta else []:
            pictures["stem" if place_.startswith("stem") else f"option {place_}"].append(cut["file"])
        for field, raw in fields:
            texts[field], unusable = clean(raw, sid, figures, bad, not SHOW_SOURCE_FIGURES, pictures.get(field))
            if not texts[field]: raise BuildError(f"{sid}: empty {field}")
            if unusable and field != "solution": readable = False
            log["bad_figures"] += [{"source_id": sid, "paper": title, "year": q["year"], "kind": kind, "field": field, "why": why, "figure": name}
                                   for why, name in unusable]
        texts["solution"] = _drop_option_name(sid, texts["solution"], edits, log["option_names_removed"])
        if sid in round_off:
            texts["stem"] += ROUND_OFF_TEXT
            log["round_off_added"].append({"source_id": sid, "before_rounding": round_off[sid]})
        if sid in REPAIRS: log["repaired"].append(sid)
        if "note" in numeric.get(sid, {}): log["numerical_notes"].append({"source_id": sid, **numeric[sid]})
        if kind == "NUM" and q["isBonus"]: log["dropped_by_nta_numerical"].append(sid)
        if q["difficulty"] is None: log["difficulty_assumed"].append(sid)
        row = {"source_id": sid, "unit": unit, "topic": topic, "paper": None, "ord": None, "kind": kind, "stem": texts["stem"],
               "options": [v for k, v in texts.items() if k.startswith("option")], "answer": answer(q, readable, numeric),
               "solution": texts["solution"], "difficulty": (q["difficulty"] or "medium").capitalize(), "year": q["year"],
               "in_syllabus": in_syllabus, "index": index}
        if sid in from_nta and row["answer"] not in (None, from_nta[sid]["answer"]):
            raise BuildError(f"{sid}: the answer {row['answer']} is not NTA's, {from_nta[sid]['answer']}")
        rows.append(row)
        if str(q["year"]) in rules and parse_title(title): papers[title].append(row)
    if strict_figures and log["bad_figures"]:
        raise BuildError(f"{len(log['bad_figures'])} figures are missing or damaged")

    ids = json.loads(ids_path.read_text()) if ids_path.exists() else {"questions": {}, "papers": {}, "topics": {}}
    topics = {f"{r['unit']['id']}/{r['topic']}": (r["unit"]["id"], r["topic"]) for r in rows}
    _allot(ids["questions"], (r["source_id"] for r in rows))
    _allot(ids["papers"], sorted(papers, key=parse_title))
    _allot(ids["topics"], topics)

    paper_rows, log["papers"] = [], []
    for title, inside in papers.items():
        inside.sort(key=lambda r: (RANK[r["unit"]["subject"]], r["kind"], r["index"]))
        for n, r in enumerate(inside, 1): r["paper"], r["ord"] = title, n
        date, shift = parse_title(title)
        rule = rules[date[:4]]
        markable = sum(r["answer"] is not None for r in inside)
        published = int(bool(rule["source"]) and markable / len(inside) >= MIN_MARKABLE)
        marks = {k: rule[k] for k in ("right", "wrong", "num_wrong", "num_max")}
        paper_rows.append((ids["papers"][title], title, date, shift, int(date[:4]), rule["minutes"], rule["expected"], json.dumps(marks), published))
        log["papers"].append({"title": title, "date": date, "shift": shift, "expected": rule["expected"], "questions": len(inside),
                              "markable": markable, "rule_confirmed": bool(rule["source"]), "published": published})
    log["papers"].sort(key=lambda p: (p["date"], p["shift"]))

    used = {r["unit"]["id"] for r in rows}
    temp = out.with_name(out.name + ".tmp")
    temp.unlink(missing_ok=True)
    con = sqlite3.connect(temp)
    try:
        con.execute("PRAGMA foreign_keys=ON")
        con.executescript(SCHEMA)
        con.executemany("INSERT INTO units(id,subject,name,ord,grade) VALUES(?,?,?,?,?)", [(u["id"], u["subject"], u["name"], u["ord"], u["grade"]) for u in _UNITS if u["id"] in used])
        con.executemany("INSERT INTO topics VALUES(?,?,?)", sorted((ids["topics"][k], *v) for k, v in topics.items()))
        con.executemany("INSERT INTO papers VALUES(?,?,?,?,?,?,?,?,?)", sorted(paper_rows))
        con.executemany("INSERT INTO questions(id,source_id,topic_id,paper_id,paper_ord,kind,stem,options,answer,solution,difficulty,year,in_syllabus) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)", sorted(
            (ids["questions"][r["source_id"]], r["source_id"], ids["topics"][f"{r['unit']['id']}/{r['topic']}"],
             ids["papers"][r["paper"]] if r["paper"] else None, r["ord"], r["kind"], r["stem"],
             json.dumps(r["options"], ensure_ascii=False), r["answer"], r["solution"], r["difficulty"], r["year"], r["in_syllabus"])
            for r in rows))
        add_exams(con)
        con.commit()
    finally:
        con.close()
    # Ids first: an id recorded for a bank that was never finished is harmless, the reverse is not.
    ids_path.write_text(json.dumps(ids, indent=0, ensure_ascii=False) + "\n")
    os.replace(temp, out)
    out.with_name(out.name + ".log.json").write_text(json.dumps(log, indent=1, ensure_ascii=False) + "\n")
    return log


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", default=SOURCE)
    ap.add_argument("--out", default=ROOT / "bank.db")
    ap.add_argument("--strict-figures", action="store_true", help="stop if any figure is missing or damaged")
    args = ap.parse_args()
    try:
        log = build(read_source(args.source), args.out, strict_figures=args.strict_figures)
    except BuildError as e:
        sys.exit(f"build stopped: {e}")
    print("dropped:", dict(Counter(d["reason"] for d in log["dropped"])))
    print("unusable figures:", dict(Counter(f"{f['why']} in {'solution' if f['field'] == 'solution' else 'question'}" for f in log["bad_figures"])))
    print("papers:", len(log["papers"]), "published:", sum(p["published"] for p in log["papers"]))
    print("wrote", args.out)


if __name__ == "__main__":
    main()
