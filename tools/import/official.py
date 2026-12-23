#!/usr/bin/env python3
"""NTA's final answer keys, used to catch wrong numerical readings.

Usage: official.py keys FOLDER          read the key PDFs' text (pdftotext -layout), write official_numericals.json
       official.py apply FOLDER OUT     merge both readings in FOLDER, check them against the keys, write OUT

The keys use NTA question ids, which our source lacks. So a reading is compared with the set of official
numerical answers for its paper and subject, not with one question.
"""
import json
import re
import sys
from collections import Counter, defaultdict
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path

from build_bank import SUBJECTS as BANK_SUBJECTS
from load import parse_title, read_source
from numeric import collect, merge, same

HERE = Path(__file__).resolve().parent
OFFICIAL = HERE / "official_numericals.json"
DISPUTED = HERE / "numeric_disputed.json"  # agreed values a later check rejected, with the reason

NTA = "https://nta.ac.in/Download/Notice/"
CDN = "https://cdnbbsr.s3waas.gov.in/s3f8e59f4b2fe7c5705bf878bbd494ccdf/uploads/"
SOURCES = {
    "2021feb-0803": NTA + "Notice_20210308221806.pdf",
    "2021mar": NTA + "Notice_20210324193450.pdf",
    "2021s3": NTA + "Notice_20210806221131.pdf",
    "2021s4": NTA + "Notice_20210915141450.pdf",
    "2022s1": NTA + "Notice_20220706175655.pdf",
    "2022s2": NTA + "Notice_20220807072316.pdf",
    "2023s1": CDN + "2023/02/2023020697.pdf",
    "s2-2023042948": CDN + "2023/04/2023042948.pdf",
    "2024s1": NTA + "Notice_20240212120843.pdf",
    "2024s2": NTA + "Notice_20240424132602.pdf",
    "2025s1": CDN + "2025/02/2025021039.pdf",
    "2025s2": CDN + "2025/04/2025041892.pdf",
}
SUBJECTS = {"Mathematics": "Maths", "Physics": "Physics", "Chemistry": "Chemistry"}
# The 2022 keys do not name subjects and use two orders. These shifts put Physics first, the others Maths first.
# Settled by comparing all six orders with the readings: the right one fits 19 to 28 of them, the next best 18 or fewer.
MATHS_FIRST, PHYSICS_FIRST = ["Maths", "Physics", "Chemistry"], ["Physics", "Chemistry", "Maths"]
STARTS_WITH_PHYSICS = {("2022-06-24", 1), ("2022-06-25", 1), ("2022-06-26", 1), ("2022-06-27", 1), ("2022-06-28", 2),
                       ("2022-06-29", 1), ("2022-06-30", 1), ("2022-07-28", 2), ("2022-07-29", 2)}

HEAD = re.compile(r"Exam Date\s*:\s*(\d\d)[.-](\d\d)[.-](\d{4})\s+(?:Exam )?Shift\s*:\s*(First|Second|1|2)([^\n]*)")
ROUNDED = "rounded per NTA key"
NUMBER = r"-?\d+(?:\.\d+)?"
ROW = re.compile(rf"(?<!\S)(\d{{3,12}})[ \t]+(D(?:rop\w*|ROP\w*)?|[A-D]|{NUMBER}(?: ?(?:or|OR|,|/) ?{NUMBER})*)(?=,?(?:\s|$))")


class KeyError_(Exception): ...


def parse_key(text):
    """{(date, shift): {subject: [accepted values, ...]}}. An empty list is a dropped question."""
    out = {}
    heads = list(HEAD.finditer(text))
    for i, m in enumerate(heads):
        day, month, year, shift, rest = m.groups()
        if re.search(r"Arch|Planning", rest): continue
        paper = (f"{year}-{month}-{day}", 2 if shift in ("Second", "2") else 1)
        body = text[m.end():heads[i + 1].start() if i + 1 < len(heads) else len(text)]
        names = [SUBJECTS[n] for n in re.findall(r"\b(Mathematics|Physics|Chemistry)\b", body)[:3]]
        names = names or (PHYSICS_FIRST if paper in STARTS_WITH_PHYSICS else MATHS_FIRST)
        answers = {int(q): v for q, v in ROW.findall(body)}
        size = 25 if year == "2025" else 30
        if len(answers) != 3 * size: raise KeyError_(f"{paper[0]} shift {paper[1]}: {len(answers)} answers")
        ordered = [answers[q] for q in sorted(answers)]
        found = {subject: [[] if v.startswith("D") else re.findall(NUMBER, v) for v in ordered[n * size:(n + 1) * size][20:]]
                 for n, subject in enumerate(names)}
        if out.setdefault(paper, found) != found: raise KeyError_(f"{paper[0]} shift {paper[1]}: two different keys")
    return out


def _fits(value, accepted): return any(same(value, a) for a in accepted)


def _rounded(value):
    """The nearest whole number, or None for a value that already is one."""
    number = Decimal(value)
    whole = number.quantize(Decimal(1), ROUND_HALF_UP)
    return None if number == whole else str(whole)


def check(merged, where, papers):
    """(answers, report). An agreed value the key does not support becomes unsure, unless it only needed
    rounding to the one official value that fits. NTA asks for whole numbers even where a question does not say so.

    `where` maps a source id to ("2024-04-08 1", subject)."""
    out, report = dict(merged), {}
    claims = defaultdict(list)
    for sid, answer in merged.items():
        if answer["status"] == "agreed": claims[where[sid][0]].append(sid)
    for paper, sids in claims.items():
        if paper not in papers:
            report.update(dict.fromkeys(sids, "no key"))
            continue
        for sid in sids:
            value, subject = merged[sid]["value"], where[sid][1]
            room = sum(_fits(value, a) for a in papers[paper][subject])
            rivals = sum(where[s][1] == subject and same(merged[s]["value"], value) for s in sids)
            report[sid] = "not in key" if not room else "too many" if rivals > room else "match"
            if report[sid] == "match": continue
            out[sid] = {"value": None, "status": "unsure"}
            whole = _rounded(value)
            if not whole or sum(_fits(whole, a) for a in papers[paper][subject]) != 1: continue
            if sum(where[s][1] == subject and same(_rounded(merged[s]["value"]) or merged[s]["value"], whole) for s in sids) == 1:
                out[sid] = {"value": whole, "status": "agreed", "read": value, "note": ROUNDED}
                report[sid] = ROUNDED
    return out, report


def overrule(answers, disputed):
    """Make each disputed value unsure, keeping what was read and why it was rejected."""
    return answers | {sid: {"value": None, "status": "unsure", "read": answers[sid]["value"], "note": reason} for sid, reason in disputed.items()}


def papers_of(source):
    """{source_id: ("2024-04-08 1", subject)} for questions in a dated paper."""
    out = {}
    for q in source:
        title = parse_title(q["paperTitle"])
        if title: out[q["question_id"]] = (f"{title[0]} {title[1]}", BANK_SUBJECTS[q["parent_subject"]])
    return out


def write_keys(folder):
    papers = {}
    for name in SOURCES:
        for (date, shift), key in parse_key((folder / f"{name}.txt").read_text()).items():
            papers[f"{date} {shift}"] = key
    OFFICIAL.write_text(json.dumps({"sources": list(SOURCES.values()), "papers": dict(sorted(papers.items()))}, separators=(",", ":")).replace('"20', '\n"20') + "\n")
    print(len(papers), "papers", dict(Counter(p[:4] for p in papers)))


def apply(folder, out):
    where = papers_of(read_source())
    merged = merge(collect(folder, "a"), collect(folder, "b"))
    checked, report = check(merged, where, json.loads(OFFICIAL.read_text())["papers"])
    checked = overrule(checked, json.loads(DISPUTED.read_text()))
    out.write_text(json.dumps(checked, indent=0) + "\n")
    print("agreed:", sum(a["status"] == "agreed" for a in merged.values()), "after the key check and disputes:", sum(a["status"] == "agreed" for a in checked.values()))
    for (year, result), n in sorted(Counter((where[i][0][:4], r) for i, r in report.items()).items()): print(year, result, n)


def main():
    command, *paths = sys.argv[1:]
    {"keys": write_keys, "apply": apply}[command](*map(Path, paths))


if __name__ == "__main__":
    main()
