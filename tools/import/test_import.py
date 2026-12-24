import hashlib
import html
import json
import pickle
import re
import shutil
import sqlite3
from collections import Counter
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path

import pytest
from PIL import Image

import build_bank
from build_bank import FIGURES, BuildError, answer, build, clean, place
from load import SOURCE, HashMismatch, UnsafePickle, parse_title, read_source
from nta_figures import cut_out, file_name, read_list, uses

CDN = "https://imagex.cdn.examgoal.net"


# Loader

def test_blocks_code_in_pickle(tmp_path):
    class Evil:
        def __reduce__(self): return (print, ("ran",))
    f = tmp_path / "x.pkl"; f.write_bytes(pickle.dumps(Evil()))
    with pytest.raises(UnsafePickle): read_source(f, check_hash=False)


def test_refuses_a_different_file(tmp_path):
    f = tmp_path / "x.pkl"; f.write_bytes(pickle.dumps({}))
    with pytest.raises(HashMismatch): read_source(f)


def test_source_is_plain_dicts(source):
    assert len(source) == 14973
    assert {type(q) for q in source} == {dict}
    assert {q["parent_subject"] for q in source} == {"Physics", "Chemistry", "Mathematics"}


# Titles

@pytest.mark.parametrize("title,want", [
    ("JEE Main 2025 (Online) 7th April Evening Shift", ("2025-04-07", 2)),
    ("JEE Main 2020 (Online) 8th January Evening Slot", ("2020-01-08", 2)),
    ("JEE Main 2021 (Online) 26th February Morning Shift", ("2021-02-26", 1)),
    ("JEE Main 2021 (Online) 22th July Evening Shift", ("2021-07-22", 2)),
])
def test_title(title, want): assert parse_title(title) == want


@pytest.mark.parametrize("title", ["AIEEE 2002", "JEE Main 2018 (Offline)", "", None])
def test_title_without_a_date(title): assert parse_title(title) is None


def test_titles_agree_with_exam_dates(source):
    dated = [q for q in source if q["examDate"] and parse_title(q["paperTitle"])]
    assert len(dated) > 3000
    wrong = [q["paperTitle"] for q in dated if q["examDate"].split()[0] != parse_title(q["paperTitle"])[0]]
    assert wrong == []


# Text

def figure_name(qid, url):
    return f"{qid[:24]}-{hashlib.sha1(url.encode()).hexdigest()[:16]}"


def test_figure_becomes_local():
    url = f"{CDN}/a.png"
    name = figure_name("q1", url)
    html, missing = clean(f'<p>See <img src="{url}" loading="lazy"></p>', "q1", {name: name + ".webp"})
    assert html == f'<p>See <img src="/static/qimg/{name}.webp" alt="Figure"></p>'
    assert missing == []


def test_figure_saved_under_its_original_address():
    url = f"{CDN}/image/a.png"
    name = figure_name("q1", url)
    html, missing = clean(f'<img src="{CDN}/fly/a.png?format=png" data-orsrc="{url}">', "q1", {name: name + ".svg"})
    assert html == f'<img src="/static/qimg/{name}.svg" alt="Figure">'
    assert missing == []


def test_figure_inside_picture_is_kept():
    url = f"{CDN}/a.png"
    name = figure_name("q1", url)
    html, _ = clean(f'<picture><source srcset="{CDN}/b.png"><img src="{url}"></picture>', "q1", {name: name + ".webp"})
    assert html == f'<img src="/static/qimg/{name}.webp" alt="Figure">'


def test_missing_figure_is_said_and_reported():
    html, missing = clean(f'<p>Find x.</p><img src="{CDN}/a.png">', "q1", {})
    assert html == "<p>Find x.</p> Figure not available"
    assert missing == [("missing", f"{CDN}/a.png")]


def test_damaged_figure_is_said_and_reported():
    url = f"{CDN}/a.png"
    name = figure_name("q1", url)
    html, missing = clean(f'<p>Find x.</p><img src="{url}">', "q1", {name: name + ".webp"}, {name + ".webp"})
    assert html == "<p>Find x.</p> Figure not available"
    assert missing == [("damaged", name + ".webp")]


def test_a_withheld_figure_is_said_and_reported():
    url = f"{CDN}/a.png"
    name = figure_name("q1", url)
    html, missing = clean(f'<p>Find x.</p><img src="{url}">', "q1", {name: name + ".webp"}, withheld=True)
    assert html == "<p>Find x.</p> Figure not available"
    assert missing == [("withheld", name + ".webp")]


def test_a_missing_picture_from_nta_stops_the_build(some, tmp_path, monkeypatch):
    listed = read_list()
    next(iter(listed["questions"].values()))["stem"] = [{"image": "x.jpg", "file": "not-there.webp"}]
    monkeypatch.setattr(build_bank, "read_list", lambda: listed)
    with pytest.raises(BuildError, match="not-there.webp"): build(some, tmp_path / "b.db", tmp_path / "ids.json")
    assert list(tmp_path.iterdir()) == []


def test_ntas_figures_take_the_place_of_the_sources_in_order():
    html, missing = clean(f'<p>A <img src="{CDN}/a.png"> or B <img src="{CDN}/b.png"></p>', "q1", {}, restored=["q1-stem1-aa.webp", "q1-stem2-bb.webp"])
    assert html == ('<p>A <img src="/static/qimg/nta/q1-stem1-aa.webp" alt="Figure"> or B '
                    '<img src="/static/qimg/nta/q1-stem2-bb.webp" alt="Figure"></p>')
    assert missing == []


@pytest.mark.parametrize("restored", [["one.webp"], ["one.webp", "two.webp", "three.webp"]])
def test_every_figure_of_a_restored_text_needs_its_own_picture(restored):
    with pytest.raises(BuildError, match="figures"):
        clean(f'<img src="{CDN}/a.png"><img src="{CDN}/b.png">', "q1", {}, restored=restored)


@pytest.mark.parametrize("raw,want", [
    ("if $$0&lt;x&lt;a$$ then", r"if \(0< x< a\) then"),
    ("$$a<b$$ and $$c>d$$", r"\(a< b\) and \(c>d\)"),
    ("also <K.E.> = 2", "also < K.E.> = 2"),
])
def test_less_than_survives(raw, want): assert clean(raw, "q1", {})[0] == want


@pytest.mark.parametrize("raw,want", [
    (r"at 30$$^\circ$$C. The heat of $$\mu$$F is ____", r"at 30\(^\circ\)C. The heat of \(\mu\)F is ____"),
    ("$a$$b$ then $$c$$", r"\(a\)\(b\) then \(c\)"),
    (r"$$\matrix{a & b \cr c & d}$$", r"$$\begin{matrix} a & b \\ c & d \end{matrix}$$"),
    ("$$$$x", "x"),
    ("$Mass \\ percentage \\ $", "\\(Mass \\ percentage \\ \\)"),
    (r"$\text{is equal to ____}$", r"\(\text{is equal to \_\_\_\_}\)"),
])
def test_maths_keeps_its_own_delimiters(raw, want): assert clean(raw, "q1", {})[0] == want


@pytest.mark.parametrize("raw,want", [
    (r"<table><tr><td>$$<br>\mathrm{ML}^2<br>$$<br></td><td>$x$</td></tr></table>", r"<table><tr><td>\(\mathrm{ML}^2\)<br></td><td>\(x\)</td></tr></table>"),
    ("so $$<br/><br/>\n\\therefore a = b\n<br/>$$ holds", r"so \(\therefore a = b\) holds"),
    (r"$$\int x<br>dx$$", r"\(\int x dx\)"),
])
def test_a_line_break_inside_a_formula_does_not_break_it(raw, want): assert clean(raw, "q1", {})[0] == want


FRACTION = r"{\raise0.5ex\hbox{$\scriptstyle %s$}" "\n" r"\kern-0.1em/\kern-0.15em" "\n" r"\lower0.25ex\hbox{$\scriptstyle %s$}}"
ARROWS = r"\mathbin{\lower.3ex\hbox{$\buildrel\textstyle\rightarrow\over" "\n" r" {\smash{\leftarrow}\vphantom{_{\vbox to.5ex{\vss}}}}$}}"


@pytest.mark.parametrize("raw,want", [
    ("$$x^{" + FRACTION % (3, 2) + "}$$", r"\(x^{{{3}/{2}}}\)"),
    ("$$" + FRACTION % (r"{\sqrt 3 }", 2) + "$$", r"\({{{\sqrt 3 }}/{2}}\)"),
    ("$$A " + ARROWS + " B$$", r"\(A \rightleftharpoons  B\)"),
    (r"$$v = 5 \tag{1}$$", r"\(v = 5 \quad (1)\)"),
    (r"$$Total\,divisions$$", r"\(Total\,divisions\)"),
])
def test_tex_keeps_its_content(raw, want): assert clean(raw, "q1", {})[0] == want


@pytest.mark.parametrize("raw,want", [
    ("one<?p>\n<p>two</p>", "one\n<p>two</p>"),
    ("one<!--?p--></p>", "one</p>"),
    ("<p<strong>Angular</strong></p>", "<p><strong>Angular</strong></p>"),
    ("one<b<br>two</b<br>three", "one<br>two<br>three"),
    ("<div>one</div>two", "<p>one</p>two"),
    ("one<hr>two", "one<br>two"),
    ('one<br/>two<br />three<p class="x">four</p>', "one<br>two<br>three<p>four</p>"),
    ("<h4>Step</h4>", "<p><strong>Step</strong></p>"),
])
def test_broken_markup_is_repaired(raw, want): assert clean(raw, "q1", {})[0] == want


# Mapping and answers

def q(**kw):
    return {"question_id": "q1", "parent_subject": "Physics", "chapter": "gravitation", "topic": "nope", "type": "integer",
            "isOutOfSyllabus": False, "isBonus": False, "correct_options": [], **kw}


def test_unmapped_topic_stops_the_build():
    with pytest.raises(BuildError, match="gravitation/nope"): place(q())


def test_topic_of_a_removed_unit_is_out_of_syllabus():
    unit, _, in_syllabus = place(q(chapter="communication-systems", topic="modulation-and-demodulation"))
    assert (unit["name"], in_syllabus) == ("Communication Systems", 0)


AGREED = {"q1": {"value": "9525", "status": "agreed"}}


def test_numerical_answer_needs_agreement():
    assert answer(q(), True, AGREED) == "9525"
    assert answer(q(), True, {}) is None
    assert answer(q(), True, {"q1": {"value": None, "status": "unsure"}}) is None


def test_rounded_answers_are_logged(some, tmp_path):
    sid = next(q["question_id"] for q in some if q["type"] == "integer")
    numeric = {sid: {"value": "46", "status": "agreed", "read": "45.75", "note": "rounded per NTA key"}}
    log = build(some, tmp_path / "b.db", tmp_path / "ids.json", numeric=numeric)
    assert log["numerical_notes"] == [{"source_id": sid, **numeric[sid]}]


def test_question_without_its_figure_is_never_marked():
    assert answer(q(), False, AGREED) is None
    assert answer(q(type="mcq", correct_options=["B"]), False, {}) is None
    assert answer(q(type="mcq", correct_options=["B"]), True, {}) == "B"


def test_numerical_dropped_by_nta_is_never_marked():
    assert answer(q(isBonus=True), True, AGREED) is None


def test_strict_figures_stops_the_build(some, tmp_path):
    with pytest.raises(BuildError, match="figures"): build(some, tmp_path / "b.db", tmp_path / "ids.json", strict_figures=True)
    assert list(tmp_path.iterdir()) == []


# The bank

@pytest.fixture(scope="session")
def source(): return read_source(SOURCE)


@pytest.fixture(scope="session")
def built(source, tmp_path_factory):
    folder = tmp_path_factory.mktemp("bank")
    shutil.copy(build_bank.IDS, folder / "ids.json")
    return folder / "bank.db", build(source, folder / "bank.db", folder / "ids.json")


def open_main(path):
    """The bank as these tests know it: JEE Main only. test_advanced.py covers the rest."""
    con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    con.executescript("""
        CREATE TEMP VIEW units AS SELECT * FROM main.units WHERE exam='main';
        CREATE TEMP VIEW topics AS SELECT * FROM main.topics WHERE unit_id IN (SELECT id FROM main.units WHERE exam='main');
        CREATE TEMP VIEW questions AS SELECT * FROM main.questions WHERE source_label IS NULL;""")
    return con


@pytest.fixture(scope="session")
def bank(built):
    con = open_main(built[0])
    yield con
    con.close()


def test_bank(bank):
    one = lambda q: bank.execute(q).fetchone()[0]
    assert one("select count(*) from papers where year>=2019") == 144
    assert one("select count(*) from questions where stem like '%http%<img%'") == 0
    names = {r[0] for r in bank.execute("select name from units")}
    assert not names & {"Mechanics","Modern Physics","Electricity","Organic Chemistry","Inorganic Chemistry","Physical Chemistry","Algebra","Calculus","Coordinate Geometry"}


def test_every_paper_has_three_subjects(bank):
    assert not bank.execute("""select p.title from papers p join questions q on q.paper_id=p.id join topics t on t.id=q.topic_id
      join units u on u.id=t.unit_id where p.year>=2019 group by p.id having count(distinct u.subject)<>3""").fetchall()


def test_only_unusable_questions_are_dropped(bank, built, source):
    log = built[1]
    kept = dict(bank.execute("select kind,count(*) from questions group by 1"))
    assert kept == {"MCQ": 11680, "NUM": 3263}
    assert Counter(d["reason"] for d in log["dropped"]) == {"more than one answer": 23, "no answer (dropped by NTA)": 7}
    assert sum(kept.values()) + len(log["dropped"]) == len(source)


def test_mcq_is_unmarked_only_for_a_logged_reason(bank, built):
    unmarked = {r[0] for r in bank.execute("select source_id from questions where kind='MCQ' and answer is null")}
    logged = {f["source_id"] for f in built[1]["bad_figures"] if f["kind"] == "MCQ" and f["field"] != "solution"}
    disputed = json.loads(build_bank.DISPUTED.read_text())
    assert len(disputed) == 69 and all(disputed.values())
    assert unmarked == logged | disputed.keys() and len(unmarked) < 1305


def test_answers_that_differ_from_ntas_key_are_not_marked(bank):
    reasons = json.loads(build_bank.DISPUTED.read_text()) | json.loads((build_bank.HERE / "numeric_disputed.json").read_text())
    differ = [sid for sid, reason in reasons.items() if reason.startswith("NTA's final key")]
    assert len(differ) == 77
    for sid in differ:
        assert bank.execute("select answer from questions where source_id=?", (sid,)).fetchone() == (None,), sid


def test_no_formula_holds_a_tag_or_is_left_open(bank):
    broken = []
    for sid, *texts in bank.execute("select source_id,stem,options,solution from questions"):
        for text in (texts[0], *json.loads(texts[1]), texts[2]):
            formulas = ["".join(m) for m in re.findall(r"\$\$(.*?)\$\$|\\\((.*?)\\\)|\\\[(.*?)\\\]", text, flags=re.S)]
            paired = text.count("$$") % 2 == 0 and text.count(r"\(") == text.count(r"\)")
            if not paired or any(re.search(r"</?[a-zA-Z]+[^<>]*>", f) for f in formulas): broken.append(sid)
    assert broken == []


def content(text):
    """The letters and digits a reader sees, without tags, TeX commands or lengths."""
    text = html.unescape(text)
    text = re.sub(r"<style.*?</style>|<!--.*?-->|<img[^>]*>", "", text, flags=re.S)
    text = re.sub(r"<\?p>|</[^<>]*>|</?(?:b|p)(?=<)", "", text)  # tags broken in the source
    text = re.sub(r"</?(?:picture|source|col|colgroup|br|p|su[bp]|strong|[bi]|em|u|[ou]l|li|table|tbody|thead|t[rhd]|span|div|blockquote|pre|code|hr|h\d)\b(?:\s[^<>]*)?/?>", "", text, flags=re.I)
    text = re.sub(r"\\(?:raise|lower|kern)-?[\d.]+(?:ex|em|pt)|\\vbox to[\d.]+ex|\\(?:begin|end)\{[a-z]*\}", "", text)
    text = text.replace("Figure not available", "")
    return re.sub(r"[\W_]", "", re.sub(r"\\[a-zA-Z]+", "", text))


def test_no_letter_or_digit_vanishes(bank, source):
    rows = {sid: (stem, *json.loads(options), solution) for sid, stem, options, solution in
            bank.execute("select source_id,stem,options,solution from questions")}
    edited = build_bank.REPAIRS.keys() | json.loads(build_bank.OPTION_NAMES.read_text())["edits"].keys()
    lost = []
    for q in source:
        if q["question_id"] not in rows or q["question_id"] in edited: continue
        raw = (q["question"], *(o["content"] for o in q["options"] or []), q["explanation"])
        for i, (before, after) in enumerate(zip(raw, rows[q["question_id"]], strict=True)):
            if content(before) != content(after.removesuffix(build_bank.ROUND_OFF_TEXT)): lost.append((q["question_id"], i))
    assert lost == []
    assert not bank.execute(r"select source_id from questions where stem||options||solution like '%\hbox%' or stem||options||solution like '%\raise%'").fetchall()


def test_solutions_do_not_name_another_option(bank, built):
    reviewed = json.loads(build_bank.OPTION_NAMES.read_text())
    letter = {"1": "A", "2": "B", "3": "C", "4": "D"}
    wrong = []
    for sid, solution, right in bank.execute("select source_id,solution,answer from questions where kind='MCQ' and answer is not null"):
        text = re.sub(r"\\\(\s*([A-D1-4])\s*\\\)", r"\1", re.sub(r"<[^>]+>", " ", solution)).strip()[-260:]
        named = re.findall(r"\b(?:option|choice)\s*(?:is\s*)?[-:]?\s*[(\[]?\s*([a-d1-4])\s*[)\]]?(?![\w.])", text, flags=re.I)
        if named and letter.get(named[-1], named[-1].upper()) != right and sid not in reviewed["agrees"]: wrong.append(sid)
    assert wrong == []
    assert {e["source_id"] for e in built[1]["option_names_removed"]} == reviewed["edits"].keys()


def test_options_are_in_letter_order(source):
    for q in source:
        if q["options"]: assert [o["identifier"] for o in q["options"]] in (list("ABCD"), list("1234"))


def test_answers_match_the_source(bank, source):
    letter = {"1": "A", "2": "B", "3": "C", "4": "D"}
    want = {q["question_id"]: letter.get(q["correct_options"][0], q["correct_options"][0])
            for q in source if q["type"] == "mcq" and q["correct_options"]}
    got = dict(bank.execute("select source_id,answer from questions where kind='MCQ' and answer is not null"))
    assert len(got) > 10000 and got == {sid: want[sid] for sid in got}


def test_numericals_carry_only_agreed_answers(bank, built, source):
    numeric = json.loads(build_bank.NUMERIC.read_text())
    want = {sid: a["value"] for sid, a in numeric.items() if a["status"] == "agreed"}
    without_figure = {f["source_id"] for f in built[1]["bad_figures"] if f["field"] == "stem"}
    dropped = {q["question_id"] for q in source if q["isBonus"]}
    restored = {sid: r["answer"] for sid, r in read_list()["questions"].items() if not r["options"] and sid not in dropped}
    kinds = dict(bank.execute("select source_id,kind from questions"))
    want = {sid: v for sid, v in want.items() if sid not in without_figure} | {sid: v for sid, v in restored.items() if kinds[sid] == "NUM"}
    assert dict(bank.execute("select source_id,answer from questions where kind='NUM' and answer is not null")) == want
    assert len(want) > 2000 and all(re.fullmatch(r"-?\d+(\.\d+)?", v) and len(v) <= 20 for v in want.values())


ASKS_TO_ROUND = re.compile(r"nearest|round(?:ed)?[ -]*(?:off|to|up)|closest|near integer|integer answer", re.I)


def test_rounded_answers_tell_the_student_to_round(bank, built, source):
    """A whole-number answer needs an exact match, so the question must say that it is rounded."""
    listed = json.loads(build_bank.ROUND_OFF.read_text())
    numeric = json.loads(build_bank.NUMERIC.read_text())
    per_key = {sid for sid, a in numeric.items() if a["status"] == "agreed" and "read" in a}
    assert per_key <= listed["add"].keys()

    raw = {q["question_id"]: q["question"] for q in source}
    assert [sid for sid in listed["add"] if ASKS_TO_ROUND.search(raw[sid])] == []
    assert {e["source_id"]: e["before_rounding"] for e in built[1]["round_off_added"]} == listed["add"]

    silent = []
    for sid, stem, solution, value in bank.execute("select source_id,stem,solution,answer from questions where kind='NUM' and answer is not null"):
        if sid in listed["add"]:
            assert stem.endswith("<p>(Round off to the nearest whole number.)</p>")
            assert Decimal(listed["add"][sid]).quantize(Decimal(1), ROUND_HALF_UP) == Decimal(value) != Decimal(listed["add"][sid]), sid
        if ASKS_TO_ROUND.search(stem) or sid in listed["exact"] or "." in value: continue
        end = re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", solution)).strip()[-420:]
        decimals = [float(d) for d in re.findall(r"(?<![\d.])-?\d+\.\d+(?![\d.])", end)]
        if any(d != float(value) and d and abs(d - float(value)) <= 0.5 for d in decimals): silent.append(sid)
    assert silent == []


def test_options(bank):
    for kind, options in bank.execute("select kind,options from questions"):
        options = json.loads(options)
        assert len(options) == (4 if kind == "MCQ" else 0) and all(options)


def test_paper_order(bank, source):
    place_in_source = {q["question_id"]: i for i, q in enumerate(source)}
    rank = {"Physics": 0, "Chemistry": 1, "Maths": 2}
    papers = {}
    for paper, ord_, subject, kind, sid in bank.execute("""select q.paper_id,q.paper_ord,u.subject,q.kind,q.source_id from questions q
        join topics t on t.id=q.topic_id join units u on u.id=t.unit_id where q.paper_id is not null order by 1,2"""):
        papers.setdefault(paper, []).append((ord_, (rank[subject], kind, place_in_source[sid])))
    assert len(papers) == 144
    for rows in papers.values():
        assert [o for o, _ in rows] == list(range(1, len(rows) + 1))
        assert [k for _, k in rows] == sorted(k for _, k in rows)


def test_paper_dates_and_size(bank):
    for title, date, shift, year, expected, n in bank.execute("""select p.title,p.date,p.shift,p.year,p.expected,count(*)
        from papers p join questions q on q.paper_id=p.id group by p.id"""):
        assert parse_title(title) == (date, shift) and date.startswith(str(year))
        assert 70 <= n <= expected, title


def test_only_confirmed_and_markable_papers_are_published(bank):
    rules = json.loads(build_bank.RULES.read_text())
    for title, year, published, share in bank.execute("""select p.title,p.year,p.published,avg(q.answer is not null)
        from papers p join questions q on q.paper_id=p.id group by p.id"""):
        assert published == int(bool(rules[str(year)]["source"]) and share >= 0.8), title


def test_papers_carry_their_year_rule(bank):
    rules = json.loads(build_bank.RULES.read_text())
    assert {y for y, in bank.execute("select distinct year from papers")} == {int(y) for y in rules}
    for year, stored in bank.execute("select distinct year,rules from papers"):
        assert json.loads(stored) == {k: rules[str(year)][k] for k in ("right", "wrong", "num_wrong", "num_max")}


ALLOWED_TAG = re.compile(r'</?(?:br|p|sup|sub|b|strong|i|em|u|ol|ul|li|table|tbody|thead|tr|th|td|span)>'
                         r'|<img src="/static/qimg/((?:nta/)?[\w-]+\.(?:webp|svg))" alt="Figure">')


def test_text_is_clean_and_figures_exist(bank):
    bad, figures = [], set()
    for sid, stem, options, solution in bank.execute("select source_id,stem,options,solution from questions"):
        for text in (stem, solution, *json.loads(options)):
            assert text.strip(), sid
            figures.update(m for m in ALLOWED_TAG.findall(text) if m)
            rest = ALLOWED_TAG.sub("", text)
            if re.search(r"<\S|examgoal|\bdata-orsrc|=\"\"|[\ue000-\uf8ff]", rest): bad.append((sid, rest[:200]))
    assert bad == []
    assert len(figures) > 1600
    assert [f for f in figures if not (FIGURES / f).is_file()] == []
    assert not figures & build_bank.bad_figures()


def figures_by_place(bank):
    """[(source id, stem1 or stem2 or A to D or solution, file)] for every figure in the bank."""
    found = []
    for sid, stem, options, solution in bank.execute("select source_id,stem,options,solution from questions"):
        found += [(sid, f"stem{n}", f) for n, f in enumerate(filter(None, ALLOWED_TAG.findall(stem)), 1)]
        found += [(sid, letter, f) for letter, text in zip("ABCD", json.loads(options)) for f in filter(None, ALLOWED_TAG.findall(text))]
        found += [(sid, "solution", f) for f in filter(None, ALLOWED_TAG.findall(solution))]
    return found


def test_no_figure_comes_from_the_source(bank):
    assert build_bank.SHOW_SOURCE_FIGURES is False
    assert [f for f in figures_by_place(bank) if not f[2].startswith("nta/")] == []


def test_every_figure_from_nta_is_used_once_in_its_place(bank):
    want = {(sid, place, "nta/" + cut["file"]) for sid, r in read_list()["questions"].items() for place, cut in uses(r)}
    found = [f for f in figures_by_place(bank) if f[2].startswith("nta/")]
    assert set(found) == want and len(found) == len(want) == len({f for *_, f in want})
    assert [f for *_, f in want if not (FIGURES / f).is_file()] == []


@pytest.mark.parametrize("shaded,kept", [(True, True), (False, False)])
def test_a_shaded_area_keeps_its_grey_when_marked_so(shaded, kept):
    picture = Image.new("RGB", (60, 60), "white")
    picture.paste((0, 0, 0), (5, 5, 55, 55))
    picture.paste((235, 235, 235), (10, 10, 50, 50))
    middle = cut_out(picture, {"image": "x.jpg", "shaded": True} if shaded else {"image": "x.jpg"}).convert("L").getpixel((33, 33))
    assert (middle < 245) is kept


def test_ntas_figures_are_the_ones_that_were_checked():
    """The name holds a hash of the picture, so a file that was changed or mixed up shows."""
    for sid, r in read_list()["questions"].items():
        for place, cut in uses(r):
            picture = Image.open(FIGURES / "nta" / cut["file"]).convert("RGB")
            assert cut["file"] in (file_name(sid, place, picture), file_name(sid, place, picture.convert("L"))), cut["file"]
            assert 40 <= picture.width <= 950 and picture.getpixel((0, 0)) == (255, 255, 255)


def test_a_restored_question_is_marked_as_nta_marks_it(bank, source):
    listed = read_list()
    dropped = {q["question_id"] for q in source if q["isBonus"]}
    answers = dict(bank.execute("select source_id,answer from questions"))
    assert {sid for sid in listed["questions"] if answers[sid] is None} <= dropped
    assert [sid for sid, r in listed["questions"].items() if answers[sid] not in (None, r["answer"])] == []
    assert not listed["refused"].keys() & listed["questions"].keys() and all(listed["refused"].values())


def test_a_restored_number_is_the_one_in_ntas_key(bank):
    kinds = dict(bank.execute("select source_id,kind from questions"))
    numbers = [r for sid, r in read_list()["questions"].items() if kinds[sid] == "NUM"]
    assert len(numbers) > 250
    assert [r for r in numbers if {Decimal(v) for v in r["nta_key"].split(" to ")} != {Decimal(r["answer"])}] == []


def test_a_restored_figure_names_its_paper(bank):
    listed = read_list()
    titles = dict(bank.execute("select q.source_id,p.title from questions q join papers p on p.id=q.paper_id"))
    for sid, r in listed["questions"].items():
        paper = listed["papers"][r["pdf"]]
        assert paper["paper"] == titles[sid] and paper["address"] == f"https://nta.ac.in/Download/ExamPaper/{r['pdf']}.pdf"


def test_the_switch_shows_the_sources_undamaged_figures(source, tmp_path, monkeypatch):
    monkeypatch.setattr(build_bank, "SHOW_SOURCE_FIGURES", True)
    shutil.copy(build_bank.IDS, tmp_path / "ids.json")
    log = build(source, tmp_path / "bank.db", tmp_path / "ids.json")
    assert {f["why"] for f in log["bad_figures"]} == {"missing", "damaged"}
    with sqlite3.connect(tmp_path / "bank.db") as con:
        files = {f for _, _, f in figures_by_place(con)}
    assert any(not f.startswith("nta/") for f in files) and any(f.startswith("nta/") for f in files)


def test_bad_figures_are_logged(bank, built):
    said = {r[0] for r in bank.execute("select source_id from questions where stem||options||solution like '%Figure not available%'")}
    assert said == {f["source_id"] for f in built[1]["bad_figures"]}


def test_removed_units_hold_nothing_in_syllabus(bank):
    removed = {u["name"] for u in json.loads(build_bank.UNITS.read_text())["units"] if u["removed"]}
    live = {r[0] for r in bank.execute("""select distinct u.name from units u join topics t on t.unit_id=u.id
        join questions q on q.topic_id=t.id where q.in_syllabus=1""")}
    every = {r[0] for r in bank.execute("select name from units")}
    assert len(removed) == 11 and live == every - removed


def test_units_without_questions_are_left_out(bank):
    empty = bank.execute("select name from units where id not in (select unit_id from topics)").fetchall()
    assert empty == []
    assert not bank.execute("select 1 from units where name='Vector Algebra'").fetchone()


CLASS_12 = {
    "Physics": {"Electrostatics", "Current Electricity", "Magnetic Effects of Current and Magnetism",
                "Electromagnetic Induction and Alternating Currents", "Electromagnetic Waves", "Optics",
                "Dual Nature of Matter and Radiation", "Atoms and Nuclei", "Electronic Devices"},
    "Chemistry": {"Solutions", "Chemical Kinetics", "d- and f-Block Elements", "Coordination Compounds",
                  "Organic Compounds Containing Halogens", "Organic Compounds Containing Oxygen",
                  "Organic Compounds Containing Nitrogen", "Biomolecules"},
    "Maths": {"Matrices and Determinants", "Integral Calculus", "Differential Equations", "Vector Algebra"},
}


def test_every_unit_has_its_class(bank):
    units = json.loads(build_bank.UNITS.read_text())["units"]
    assert {(u["subject"], u["name"]) for u in units if u["grade"] == 12} == {(s, n) for s, names in CLASS_12.items() for n in names}
    assert {u["grade"] for u in units} == {11, 12}
    assert dict(bank.execute("select id,grade from units")).items() <= {u["id"]: u["grade"] for u in units}.items()


# Ids that student data relies on

def ids_in(path):
    con = open_main(path)
    out = {"questions": dict(con.execute("select source_id,id from questions")), "papers": dict(con.execute("select title,id from papers")),
           "units": dict(con.execute("select subject||name,id from units")), "topics": dict(con.execute("select unit_id||'/'||name,id from topics"))}
    con.close()
    return out


def test_rebuild_is_identical(source, built, tmp_path):
    shutil.copy(built[0].parent / "ids.json", tmp_path / "ids.json")
    build(source, tmp_path / "again.db", tmp_path / "ids.json")
    dump = lambda p: hashlib.sha256("\n".join(sqlite3.connect(p).iterdump()).encode()).hexdigest()
    assert dump(tmp_path / "again.db") == dump(built[0])


@pytest.fixture(scope="session")
def some(source):
    """Real questions, few enough to build several times: two whole papers and a slice of the older ones."""
    papers = {"JEE Main 2020 (Online) 9th January Evening Slot", "JEE Main 2025 (Online) 7th April Evening Shift"}
    return [q for q in source if q["paperTitle"] in papers] + [q for q in source if q["year"] == 2002]


def test_ids_survive_a_removed_question(some, tmp_path):
    source = some
    ids = tmp_path / "ids.json"
    gone, last = source[100], source[-1]
    build(source[:-1], tmp_path / "1.db", ids)
    first = ids_in(tmp_path / "1.db")
    build([q for q in source if q is not gone], tmp_path / "2.db", ids)
    second = ids_in(tmp_path / "2.db")

    top = max(first["questions"].values())
    retired = first["questions"].pop(gone["question_id"])
    assert second["questions"].pop(last["question_id"]) == top + 1
    assert second["questions"] == first["questions"]
    for kind in ("papers", "units", "topics"):
        assert [name for name, id_ in second[kind].items() if first[kind].get(name, id_) != id_] == []
    assert json.loads(ids.read_text())["questions"][gone["question_id"]] == retired

    build(source, tmp_path / "3.db", ids)
    assert ids_in(tmp_path / "3.db")["questions"][gone["question_id"]] == retired


def test_retired_last_id_is_not_reused(some, tmp_path):
    source = some
    ids = tmp_path / "ids.json"
    build(source, tmp_path / "1.db", ids)
    top = max(ids_in(tmp_path / "1.db")["questions"].values())
    new = {**source[-1], "question_id": "new"}
    build(source[:-1] + [new], tmp_path / "2.db", ids)
    assert ids_in(tmp_path / "2.db")["questions"]["new"] == top + 1


def test_committed_ids_cover_the_bank(built):
    assert (built[0].parent / "ids.json").read_text() == build_bank.IDS.read_text()
