import json
import re
import sqlite3

import pytest

import advanced
import build_bank


@pytest.fixture(scope="module")
def added():
    con = sqlite3.connect(":memory:")
    con.executescript(build_bank.SCHEMA)
    build_bank._load_units()
    build_bank.add_exam(con, advanced, "advanced", build_bank.FIRST_ADVANCED_TOPIC)
    return con


def test_every_question_is_in_or_skipped_for_a_reason(added):
    skip = json.loads((advanced.HERE / "skip.json").read_text())
    assert added.execute("SELECT count(*) FROM questions").fetchone()[0] == 515 - len(skip) and all(skip.values())


def test_answers_fit_their_kind(added):
    for kind, answer, options in added.execute("SELECT kind, answer, options FROM questions"):
        letters = len(json.loads(options))
        assert letters == (0 if kind == "NUM" else 4)
        if kind == "NUM": float(answer)
        else: assert set(answer) <= set("ABCD") and list(answer) == sorted(set(answer)) and (kind == "MULTI" or len(answer) == 1)


def test_units_are_apart_from_main(added):
    assert added.execute("SELECT count(*) FROM units WHERE exam<>'advanced' OR id<1000").fetchone()[0] == 0
    assert added.execute("SELECT count(*) FROM units u WHERE NOT EXISTS(SELECT 1 FROM topics t JOIN questions q ON q.topic_id=t.id WHERE t.unit_id=u.id)").fetchone()[0] == 0


@pytest.mark.parametrize("text, stem, options", [
    ("Pick\n\n(A) $1$\n\n(B) $2$\n\n(C) $3$\n\n(D) $4$", "Pick", ["$1$", "$2$", "$3$", "$4$"]),
    ("Pick\n[A] one\n[B] two\n[C] Coke (C) burns\n[D] four", "Pick", ["one", "two", "Coke (C) burns", "four"]),
    ("Pick\n\n$[\\mathrm{A}] \\quad x$\n\n$[\\mathrm{B}] y$\n\n$[\\mathrm{C}] z$\n\n[D] $w$", "Pick", ["$ x$", "$ y$", "$ z$", "$w$"]),
])
def test_options_are_found(text, stem, options):
    assert advanced.split(text) == (stem, options)


def test_no_tex_is_left_outside_the_maths(added):
    for sid, stem, options in added.execute("SELECT source_id, stem, options FROM questions"):
        for text in [stem, *json.loads(options)]:
            outside = re.sub(r"\\\(.*?\\\)|\$\$.*?\$\$", "", text, flags=re.S)
            assert text.strip() and not re.search(r"\\[a-zA-Z]+|(?<!\\)\$", outside), sid


def test_maths_and_tables():
    assert advanced.rich("If $a<b$ then\n\n\\[ x \\]") == "<p>If \\(a< b\\) then</p><p>$$x$$</p>"
    assert advanced.rich("\\begin{tabular}{|c|c|}\\hline a & $b$ \\\\ \\hline 1 & 2 \\\\ \\end{tabular}") == "<table><tr><th>a</th><th>\\(b\\)</th></tr><tr><td>1</td><td>2</td></tr></table>"
    assert advanced.rich("Match\nList-I\n(I) one\n(II) two\nthat wraps\n\nList-II\n(P) x") == "<p>Match<br>List-I<br>(I) one<br>(II) two that wraps</p><p>List-II<br>(P) x</p>"
