#!/usr/bin/env python3
"""Numerical answers, read twice from the worked solutions.

Usage: numeric.py export [--to /tmp/wp-num]
"""
import argparse
import json
import random
import re
from decimal import Decimal, InvalidOperation
from pathlib import Path

from build_bank import bad_figures, clean, local_figures
from load import read_source

FOLDER = Path("/tmp/wp-num")
SIZE = 50


def _number(value):
    """A finite Decimal, or None for anything that is not a plain number."""
    if value is None or isinstance(value, bool): return None
    try:
        number = Decimal(str(value).strip())
    except InvalidOperation:
        return None
    return number if number.is_finite() else None


def _written(number):
    text = format(number, "f")
    if "." in text: text = text.rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def same(a, b):
    a, b = _number(a), _number(b)
    return a is not None and a == b


def merge(first, second):
    """{id: {"value", "status"}}: agreed only when both readings give the same number."""
    out = {}
    for key in sorted(first.keys() | second.keys()):
        agreed = same(first.get(key), second.get(key))
        out[key] = {"value": _written(_number(first[key])) if agreed else None, "status": "agreed" if agreed else "unsure"}
    return out


class Incomplete(Exception): ...


def collect(folder, run):
    """One whole reading, {id: answer}. Batches of run "b" may be named b-001, b1-001 and so on."""
    out = {}
    for batch in sorted(Path(folder).glob(f"{run}*-*.json")):
        ids = {item["source_id"] for item in json.loads(batch.read_text())}
        result = batch.parent / "out" / batch.name
        answers = json.loads(result.read_text()) if result.exists() else {}
        if answers.keys() != ids: raise Incomplete(f"{batch.name}: {len(ids - answers.keys())} missing, {len(answers.keys() - ids)} unknown")
        out.update(answers)
    return out


def plain(html):
    """Readable text from the bank's HTML. Maths stays as TeX."""
    text = re.sub(r"<sub>(.*?)</sub>", r"_{\1}", html, flags=re.S)
    text = re.sub(r"<sup>(.*?)</sup>", r"^{\1}", text, flags=re.S)
    text = re.sub(r"<img [^>]*>", "[figure]", text)
    text = re.sub(r"</t[dh]>\s*<t[dh]>", " | ", text)
    text = re.sub(r"<li>", "\n- ", text)
    text = re.sub(r"<br>|</?(?:p|tr|table|ul|ol)>", "\n", text)
    text = re.sub(r"</?[a-z]+>", "", text)
    return re.sub(r"\s*\n\s*", "\n", text).strip()


def export_batches(source, folder=FOLDER, size=SIZE):
    """Write a-NNN.json and b-NNN.json for the two readings. Returns the ids left out as unreadable or dropped by NTA."""
    folder = Path(folder)
    if any((folder / "out").glob("*")): raise FileExistsError(f"{folder}/out already holds readings")
    folder.mkdir(parents=True, exist_ok=True)
    for old in [*folder.glob("a-*.json"), *folder.glob("b-*.json")]: old.unlink()

    figures, bad = local_figures(), bad_figures()
    items, left_out = [], []
    for q in source:
        if q["type"] != "integer": continue
        stem, unusable = clean(q["question"], q["question_id"], figures, bad)
        if unusable or q["isBonus"]:
            left_out.append(q["question_id"])
            continue
        solution, _ = clean(q["explanation"], q["question_id"], figures, bad)
        items.append({"source_id": q["question_id"], "stem": plain(stem), "solution": plain(solution)})
    for run, seed in (("a", 1), ("b", 2)):
        order = random.Random(seed).sample(items, len(items))
        for n, start in enumerate(range(0, len(order), size), 1):
            (folder / f"{run}-{n:03}.json").write_text(json.dumps(order[start:start + size], indent=1, ensure_ascii=False) + "\n")
    return left_out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["export"])
    ap.add_argument("--to", default=FOLDER, type=Path)
    args = ap.parse_args()
    left_out = export_batches(read_source(), args.to)
    for run in "ab": print(run, len(list(args.to.glob(f"{run}-*.json"))), "files")
    print("left out:", len(left_out))


if __name__ == "__main__":
    main()
