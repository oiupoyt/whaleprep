import json

import pytest

import official
from official import KeyError_, check, overrule, parse_key


def page(head, subjects, per_subject, numerical, start=1001):
    """A key page: `numerical` values close each subject, option ids fill the rest."""
    columns = []
    for s, values in enumerate(numerical):
        first = start + s * per_subject
        options = [str(90000 + first + i) for i in range(per_subject - len(values))]
        columns.append([f"{first + i:>10}  {v:<10}" for i, v in enumerate(options + values)])
    return "\n".join([head, "   ".join(f"( {s} )" for s in subjects), *("     ".join(row) for row in zip(*columns))])


ORDER = ["Mathematics", "Physics", "Chemistry"]


def test_reads_the_last_ten_of_thirty():
    maths, physics, chemistry = [str(n) for n in range(10)], ["DROP"] + ["2"] * 9, ["0 or 1", "-3", "2.50"] + ["7"] * 7
    text = page("Exam Date : 08.04.2024   Exam Shift : First", ORDER, 30, [maths, physics, chemistry], start=100001)
    assert parse_key(text) == {("2024-04-08", 1): {"Maths": [[v] for v in maths], "Physics": [[]] + [["2"]] * 9,
                                                    "Chemistry": [["0", "1"], ["-3"], ["2.50"]] + [["7"]] * 7}}


def test_reads_the_last_five_of_twenty_five():
    text = page("Exam Date : 22-01-2025   Exam Shift : Second", ORDER, 25, [["1"] * 5, ["2"] * 5, ["3"] * 5], start=100001)
    assert parse_key(text) == {("2025-01-22", 2): {"Maths": [["1"]] * 5, "Physics": [["2"]] * 5, "Chemistry": [["3"]] * 5}}


def test_same_answers_in_another_language_count_once():
    one = page("Exam Date : 24.02.2021  Exam Shift : First  Course : B.E./B.Tech  Medium : Hindi", ORDER, 30, [["1"] * 10] * 3, start=100001)
    assert parse_key(one + "\f" + one) == parse_key(one)


def test_short_question_ids():
    text = page("Exam Date : 24.06.2022     Shift : 2", ORDER, 30, [["1"] * 10, ["2"] * 10, ["3"] * 10], start=131)
    assert parse_key(text)[("2022-06-24", 2)]["Chemistry"] == [["3"]] * 10


def test_a_wrapped_pair_of_options_takes_nothing_from_its_neighbours():
    """NTA prints "id  option,  next id  option" with the second option on the line below."""
    text = page("Exam Date : 29.01.2023   Shift : Second", ORDER, 30, [["1"] * 10, ["2"] * 10, ["3 or 4"] * 10], start=100001)
    text = text.replace("190040  ", "190040,").replace("\n    100021", "\n" + " " * 40 + "190041\n    100021")
    assert "190041" in text
    assert parse_key(text)[("2023-01-29", 2)] == {"Maths": [["1"]] * 10, "Physics": [["2"]] * 10, "Chemistry": [["3", "4"]] * 10}


def test_two_different_keys_for_one_shift_are_an_error():
    one, two = (page("Exam Date : 22.01.2025   Exam Shift : First", ORDER, 25, [[v] * 5] * 3, start=100001) for v in "12")
    with pytest.raises(KeyError_, match="2025-01-22"): parse_key(one + "\f" + two)


def test_unnamed_subjects_follow_the_order_of_that_shift():
    text = lambda shift: page(f"Exam Date : 28.06.2022     Shift : {shift}", [], 30, [["1"] * 10, ["2"] * 10, ["3"] * 10], start=131)
    assert {s: v[0] for s, v in parse_key(text(1))[("2022-06-28", 1)].items()} == {"Maths": ["1"], "Physics": ["2"], "Chemistry": ["3"]}
    assert {s: v[0] for s, v in parse_key(text(2))[("2022-06-28", 2)].items()} == {"Physics": ["1"], "Chemistry": ["2"], "Maths": ["3"]}


def test_architecture_pages_are_skipped():
    assert parse_key("Exam Date : 23.02.2021  Exam Shift : Second  Course : B.Arch\n( Mathematics )  ( Aptitude )\n 100001  900001") == {}


def test_a_short_page_is_an_error():
    text = page("Exam Date : 08.04.2024   Exam Shift : First", ORDER, 29, [["1"] * 10] * 3, start=100001)
    with pytest.raises(KeyError_, match="2024-04-08"): parse_key(text)


KEY = {"2024-04-08 1": {"Maths": [["5"], ["7"], ["0", "1"], []], "Physics": [["5"]], "Chemistry": []}}
WHERE = {i: ("2024-04-08 1", "Maths") for i in "abcdefg"} | {"p": ("2024-04-08 1", "Physics"), "z": ("2020-09-02 1", "Maths")}


def agreed(**values): return {k: {"value": v, "status": "agreed"} for k, v in values.items()}


def test_value_must_be_among_the_official_ones():
    out, report = check(agreed(a="5.0", b="8", p="7"), WHERE, KEY)
    assert out == {"a": {"value": "5.0", "status": "agreed"}, "b": {"value": None, "status": "unsure"}, "p": {"value": None, "status": "unsure"}}
    assert report["a"] == "match" and report["b"] == report["p"] == "not in key"


def test_either_official_value_matches():
    out, _ = check(agreed(a="0"), WHERE, KEY)
    assert out["a"]["status"] == "agreed"


def test_more_claims_than_official_values_are_all_unsure():
    out, report = check(agreed(a="5", b="5", c="7"), WHERE, KEY)
    assert [out[i]["status"] for i in "abc"] == ["unsure", "unsure", "agreed"]
    assert report["a"] == report["b"] == "too many"


ROUND = {"2024-04-08 1": {"Maths": [["46"], ["4"], ["4"], ["13"]], "Physics": [["8"]], "Chemistry": []}}


def test_unrounded_value_takes_the_official_one():
    out, report = check(agreed(a="45.75", b="12.5"), WHERE, ROUND)
    assert out["a"] == {"value": "46", "status": "agreed", "read": "45.75", "note": "rounded per NTA key"}
    assert out["b"]["value"] == "13"
    assert report["a"] == "rounded per NTA key"


@pytest.mark.parametrize("values", [
    {"a": "4.1"},                 # two official answers are 4
    {"a": "45.75", "b": "46"},    # another question already has 46
    {"a": "45.75", "b": "46.2"},  # both round to it
    {"a": "44.9"}, {"a": "-45.75"}, {"a": "47"}, {"p": "45.75"},
])
def test_rounding_needs_one_free_official_value(values):
    out, report = check(agreed(**values), WHERE, ROUND)
    first = next(iter(values))
    assert out[first] == {"value": None, "status": "unsure"} and report[first] == "not in key"


def test_paper_without_a_key_is_left_alone():
    out, report = check(agreed(z="9"), WHERE, KEY)
    assert out["z"] == {"value": "9", "status": "agreed"} and report["z"] == "no key"


def test_unsure_stays_unsure():
    out, report = check({"a": {"value": None, "status": "unsure"}}, WHERE, KEY)
    assert out["a"] == {"value": None, "status": "unsure"} and "a" not in report


def test_committed_keys_are_complete():
    keys = json.loads(official.OFFICIAL.read_text())["papers"]
    for paper, key in keys.items():
        assert {subject: len(values) for subject, values in key.items()} == dict.fromkeys(("Maths", "Physics", "Chemistry"), 5 if paper.startswith("2025") else 10), paper


def test_a_disputed_value_becomes_unsure_with_its_reason():
    out = overrule(agreed(a="5.6", b="7"), {"a": "Solved from scratch: 5.67."})
    assert out == {"a": {"value": None, "status": "unsure", "read": "5.6", "note": "Solved from scratch: 5.67."},
                   "b": {"value": "7", "status": "agreed"}}


def test_every_disputed_value_is_unsure_in_the_committed_answers():
    answers = json.loads((official.HERE / "numeric_answers.json").read_text())
    disputed = json.loads(official.DISPUTED.read_text())
    assert len(disputed) == 15
    for sid, reason in disputed.items():
        assert answers[sid]["status"] == "unsure" and answers[sid]["note"] == reason
