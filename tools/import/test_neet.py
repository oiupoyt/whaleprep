import json
import re
import sqlite3

import pytest

import build_bank
import neet


@pytest.fixture(scope="module")
def added():
    con = sqlite3.connect(":memory:")
    con.executescript(build_bank.SCHEMA)
    build_bank._load_units()
    build_bank.add_exams(con)
    return con


NEET = "SELECT q.* FROM questions q JOIN topics t ON t.id=q.topic_id JOIN units u ON u.id=t.unit_id WHERE u.exam='neet'"


def test_only_confirmed_answers_are_in(added):
    keep = json.loads((neet.HERE / "keep.json").read_text())
    data = json.loads((neet.HERE / "dataset.json").read_text())
    got = dict(added.execute(f"SELECT id, answer FROM ({NEET})"))
    assert got == {neet.FIRST_ID + int(n): answer for n, (answer, _) in keep.items()}
    for n, (answer, _) in keep.items():
        assert answer == "ABCD"[data[int(n)]["answer"]], n
        assert "2016" not in data[int(n)]["file_name"], n  # that year's answers are wrong in the source


def test_no_question_needs_a_picture(added):
    data = json.loads((neet.HERE / "dataset.json").read_text())
    for n in json.loads((neet.HERE / "keep.json").read_text()):
        q = data[int(n)]
        assert not q["image_png"] and "image_" not in q["question"] + " ".join(q["options"]), n


def test_units_fit_the_subject(added):
    data = json.loads((neet.HERE / "dataset.json").read_text())
    for qid, subject in added.execute("SELECT q.id, u.subject FROM questions q JOIN topics t ON t.id=q.topic_id JOIN units u ON u.id=t.unit_id WHERE u.exam='neet'"):
        assert data[qid - neet.FIRST_ID]["category_en"] == subject, qid
    assert added.execute("SELECT count(*) FROM units WHERE exam='neet' AND (id<=2000 OR subject='Maths')").fetchone()[0] == 0
    assert added.execute("SELECT count(*) FROM units WHERE exam='neet' AND subject='Biology'").fetchone()[0] == 10


def test_text_is_clean(added):
    for sid, stem, options in added.execute(f"SELECT source_id, stem, options FROM ({NEET})"):
        for text in [stem, *json.loads(options)]:
            outside = re.sub(r"\\\(.*?\\\)|\$\$.*?\$\$", "", text, flags=re.S)
            assert text.strip() and not re.search(r"\\|\$|[{}]", outside), sid


def test_nested_tables_and_spelled_out_lines():
    assert neet.text(r"\\\\( 5 \\\\mathrm{kg} \\\\)".replace("\\\\\\\\", "\\\\")) == r"<p>\(5 \mathrm{kg}\)</p>"
    assert neet.text("Match\\nA. One\\nB. Two") == "<p>Match<br>A. One<br>B. Two</p>"
