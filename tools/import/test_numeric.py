import json

import pytest

from load import SOURCE, read_source
from numeric import Incomplete, collect, export_batches, merge, plain, same


def test_same(): assert same("2", "2.0") and same("0.250", ".25") and not same("2", "2.1")
def test_disagreement_is_unsure(): assert merge({"a":"2"}, {"a":"3"})["a"] == {"value": None, "status": "unsure"}
def test_agreement(): assert merge({"a":"2.0"}, {"a":"2"})["a"] == {"value": "2", "status": "agreed"}
def test_one_missing_is_unsure(): assert merge({"a":"2"}, {})["a"]["status"] == "unsure"


def test_two_nulls_are_unsure(): assert merge({"a": None}, {"a": None})["a"] == {"value": None, "status": "unsure"}


@pytest.mark.parametrize("value", ["2/3", "about 5", "", "NaN", "Infinity", True])
def test_anything_but_a_number_is_unsure(value): assert merge({"a": value}, {"a": value})["a"]["status"] == "unsure"


@pytest.mark.parametrize("value,want", [("1200", "1200"), (1200, "1200"), ("1.20e3", "1200"), ("-0.50", "-0.5"), ("-0", "0"), (0.1, "0.1")])
def test_value_is_written_as_a_plain_decimal(value, want): assert merge({"a": value}, {"a": value})["a"]["value"] == want


def test_plain_text_keeps_maths_and_structure():
    html = r"<p>H<sub>2</sub>O at 10<sup>3</sup> K</p><p>\(x< 2\)<br>so <strong>5</strong></p><table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>"
    assert plain(html) == "H_{2}O at 10^{3} K\n\\(x< 2\\)\nso 5\na | b\nc | d"


@pytest.fixture(scope="module")
def source(): return read_source(SOURCE)


@pytest.fixture(scope="module")
def batches(source, tmp_path_factory):
    folder = tmp_path_factory.mktemp("num")
    unreadable = export_batches(source, folder)
    read = lambda run: [json.loads(p.read_text()) for p in sorted(folder.glob(f"{run}-*.json"))]
    return folder, read("a"), read("b"), unreadable


def test_both_readings_cover_every_readable_numerical(source, batches):
    _, a, b, left_out = batches
    numerical = {q["question_id"] for q in source if q["type"] == "integer"}
    for run in (a, b):
        ids = [item["source_id"] for batch in run for item in batch]
        assert len(ids) == len(set(ids))
        assert set(ids) == numerical - set(left_out)
        assert max(len(batch) for batch in run) <= 50
    assert {q["question_id"] for q in source if q["isBonus"] and q["type"] == "integer"} <= set(left_out)
    assert 395 <= len(left_out) <= 399


def test_batches_hold_only_what_a_reader_needs(batches):
    _, a, b, _ = batches
    for batch in a + b:
        for item in batch:
            assert set(item) == {"source_id", "stem", "solution"}
            assert item["stem"].strip() and item["solution"].strip()
            assert "Figure not available" not in item["stem"] and "<img" not in item["solution"] and "<p>" not in item["solution"]


def test_second_reading_is_reshuffled(batches):
    _, a, b, _ = batches
    groups = [{i["source_id"] for i in batch} for batch in a]
    for batch in b:
        assert max(len(g & {i["source_id"] for i in batch}) for g in groups) < 10


def test_export_does_not_run_over_existing_readings(source, batches):
    folder = batches[0]
    (folder / "out").mkdir(exist_ok=True)
    (folder / "out/a-001.json").write_text("{}")
    with pytest.raises(FileExistsError): export_batches(source, folder)


def reading(folder, name, ids, answers):
    (folder / "out").mkdir(exist_ok=True)
    (folder / f"{name}.json").write_text(json.dumps([{"source_id": i} for i in ids]))
    if answers is not None: (folder / f"out/{name}.json").write_text(json.dumps(answers))


def test_collect_joins_every_batch_of_a_reading(tmp_path):
    reading(tmp_path, "a-001", ["x", "y"], {"x": "1", "y": None})
    reading(tmp_path, "b1-001", ["y"], {"y": "2"})
    reading(tmp_path, "b2-001", ["x"], {"x": "1"})
    assert collect(tmp_path, "a") == {"x": "1", "y": None}
    assert collect(tmp_path, "b") == {"x": "1", "y": "2"}


@pytest.mark.parametrize("answers", [None, {"x": "1"}, {"x": "1", "y": "2", "z": "3"}])
def test_collect_refuses_an_incomplete_batch(tmp_path, answers):
    reading(tmp_path, "a-001", ["x", "y"], answers)
    with pytest.raises(Incomplete, match="a-001"): collect(tmp_path, "a")
