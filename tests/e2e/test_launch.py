"""The spec's "Tests that must pass", on the real server with the real question bank, at three widths.

Needs WHALEPREP_BIN and WHALEPREP_REAL_BANK. Google's side of sign-in is tested in tests/auth.rs, and sideways scroll,
keyboard use and contrast in test_everything.py.
"""
import json
import os
import re
import sqlite3
from collections import Counter

import pytest
from conftest import Exam
from playwright.sync_api import expect
from real import BINARY, RealExamSite

# The same steps as on the fixture; the `exam` fixture below puts them on a real 2024 paper.
from test_exam import test_offline_then_back, test_rejected_save_is_honest, test_reload_keeps_clock, test_slow_link_keeps_last_choice, test_time_up_submits_without_asking  # noqa: F401

BANK = os.environ.get("WHALEPREP_REAL_BANK")
pytestmark = pytest.mark.skipif(not (BINARY and BANK), reason="needs WHALEPREP_BIN and WHALEPREP_REAL_BANK")


class LaunchSite(RealExamSite):
    real_bank = True

    def __init__(self):
        super().__init__()
        self.bank = sqlite3.connect(f"file:{BANK}?mode=ro", uri=True)

    def enter(self, context):
        """Starts a published 2024 paper the way a student does, then finds its questions in the app's own copy."""
        self.context = context
        self.sign_in()
        self.welcome(context)
        self.source = self.bank.execute("SELECT id, title, minutes FROM papers WHERE published=1 AND year=2024 ORDER BY date DESC, shift DESC").fetchone()
        r = context.request.post(f"{self.origin}/papers/real/{self.source[0]}", headers={"origin": self.origin}, max_redirects=0)
        assert r.status == 303
        self.watch(r.headers["location"])

    def welcome(self, context): context.request.post(self.origin + "/welcome", form={"unit": "1"}, headers={"origin": self.origin})

    def watch(self, exam_path):
        self.attempt = exam_path.split("/")[-1].split("#")[0]
        self.deadline = self.one("SELECT deadline_at FROM attempts WHERE id=?", self.attempt)
        self.questions = [{"id": q} for (q,) in self.db.execute("SELECT q.qid FROM paper_questions q JOIN attempts a ON a.paper_id=q.paper_id WHERE a.id=? ORDER BY q.ord", (self.attempt,))]

    def in_paper(self, paper):
        """What the bank says about the questions of a made paper."""
        ids = [q for (q,) in self.db.execute("SELECT qid FROM paper_questions WHERE paper_id=? ORDER BY ord", (paper,))]
        rows = {r[0]: r for r in self.bank.execute(f"SELECT q.id, q.difficulty, q.year, u.id, u.subject FROM questions q JOIN topics t ON t.id=q.topic_id JOIN units u ON u.id=t.unit_id WHERE q.id IN ({','.join(map(str, ids))})")}
        return [rows[i] for i in ids]


@pytest.fixture(params=[390, 820, 1440])
def context(request, browser):
    c = browser.new_context(viewport={"width": request.param, "height": 844 if request.param < 900 else 900})
    c.set_default_timeout(10_000)
    yield c
    c.close()


@pytest.fixture
def site():
    s = LaunchSite()
    yield s
    s.bank.close()
    s.close()


@pytest.fixture
def exam(site, context):
    site.enter(context)
    e = Exam(site, context)
    yield e
    assert e.problems == []


@pytest.fixture
def builder(site, context):
    """builder(count, minutes, ...) uses the form as a student would and gives the made paper's id and share link."""
    site.context = context
    site.sign_in(); site.welcome(context)
    page = context.new_page()

    def build(count, minutes, difficulty=(), years=(), units=(), unseen=False):
        page.goto(site.origin + "/papers/new")
        page.wait_for_selector("[data-match]:not(:empty)")
        page.get_by_label("Questions", exact=True).fill(str(count))
        page.get_by_label("Minutes", exact=True).fill(str(minutes))
        for name in [*difficulty, *map(str, years)]: page.get_by_role("checkbox", name=name, exact=True).check()
        for name in units: page.get_by_role("checkbox", name=re.compile(rf"^{re.escape(name)} \d+$")).check()
        if unseen: page.get_by_role("checkbox", name="Only questions I have not tried yet").check()
        page.get_by_role("button", name="Make this paper").click()
        page.wait_for_selector("[data-ready]:visible")
        return page.locator("[data-start]").get_attribute("action").split("/")[2], page.locator("[data-share]").input_value()
    build.page = page
    return build


def begin(page): page.get_by_role("button", name="Start now").click(); page.wait_for_selector(".q")


def give(page, answer):
    """Answers the open question, whichever kind it is."""
    box = page.locator(".q-number input")
    if box.count(): box.fill(answer if re.match(r"^-?[\d.]+$", answer) else "123456")
    else: page.click(f".opt[data-value={answer if answer in 'ABCD' else 'A'}]")


def submit(page):
    if page.locator("[data-do=map]").is_visible(): page.click("[data-do=map]")
    page.locator(".exam-map [data-do=submit]").click()
    page.locator("#submit-dialog [data-do=send]").click()
    page.wait_for_url("**/result/**", timeout=20_000)


def test_asking_for_40_gives_40_as_chosen(site, builder):
    paper, _ = builder(40, 50, difficulty=["Medium", "Easy"], years=[2023, 2024])
    rows = site.in_paper(paper)
    assert len(rows) == len({r[0] for r in rows}) == 40
    assert {r[1] for r in rows} <= {"Easy", "Medium"} and {r[2] for r in rows} <= {2023, 2024}
    begin(builder.page)
    assert builder.page.locator(".exam-map .pal button").count() == 40
    h, m, s = map(int, builder.page.locator("[data-clock]").inner_text().split(":"))
    assert 49 * 60 < h * 3600 + m * 60 + s <= 50 * 60


def test_only_untried_questions(site, builder):
    unit, = [n for (n,) in site.bank.execute("SELECT u.name FROM units u JOIN topics t ON t.unit_id=u.id JOIN questions q ON q.topic_id=t.id WHERE u.exam='main' AND q.in_syllabus=1 AND q.answer IS NOT NULL GROUP BY u.id HAVING count(*) BETWEEN 40 AND 200 ORDER BY count(*) LIMIT 1")]
    first, _ = builder(5, 20, units=[unit])
    begin(builder.page)
    for _ in range(5): give(builder.page, "A"); builder.page.click("[data-do=next]")
    builder.page.keyboard.press("Escape")
    submit(builder.page)
    tried = {r[0] for r in site.in_paper(first)}
    assert {q for (q,) in site.db.execute("SELECT qid FROM tries")} == tried
    builder.page.goto(site.origin + "/papers/new")
    left = site.bank.execute("SELECT count(*) FROM questions q JOIN topics t ON t.id=q.topic_id JOIN units u ON u.id=t.unit_id WHERE u.exam='main' AND u.name=? AND q.in_syllabus=1 AND q.answer IS NOT NULL", (unit,)).fetchone()[0] - 5
    second, _ = builder(min(left, 90), 60, units=[unit], unseen=True)
    assert not tried & {r[0] for r in site.in_paper(second)}


def test_same_choices_give_another_paper(site, builder):
    one, two = [{r[0] for r in site.in_paper(builder(30, 60, years=[2024])[0])} for _ in range(2)]
    assert one != two


def test_real_2024_paper_matches_its_source(exam):
    site = exam.server
    wanted = [q for (q,) in site.bank.execute("SELECT id FROM questions WHERE paper_id=? ORDER BY paper_ord", (site.source[0],))]
    assert [q["id"] for q in site.questions] == wanted
    subjects = Counter(r[4] for r in site.in_paper(site.one("SELECT paper_id FROM attempts WHERE id=?", site.attempt)))
    assert set(subjects) == {"Physics", "Chemistry", "Maths"} and min(subjects.values()) >= 25
    assert sorted(exam.page.locator(".exam-groups h3").all_inner_texts()) == ["Chemistry", "Maths", "Physics"]
    assert exam.page.locator(".exam-map .pal button").count() == len(wanted)
    assert site.one("SELECT minutes FROM papers p JOIN attempts a ON a.paper_id=p.id WHERE a.id=?", site.attempt) == site.source[2] == 180


def test_nothing_changes_after_submitting(exam):
    site = exam.server
    exam.pick("A"); exam.expect_status("Saved")
    submit(exam.page)
    score = site.one("SELECT score FROM attempts WHERE id=?", site.attempt)
    qid = site.questions[0]["id"]
    for action in ("answers", "submit"):
        r = exam.context.request.post(f"{site.origin}/api/attempts/{site.attempt}/{action}", headers={"origin": site.origin}, data={"items": [{"qid": qid, "seq": site.now() + 10**9, "value": "B", "marked": False, "ms": 1}]})
        assert r.status == 409, action
    assert site.value(1) == "A" and site.one("SELECT score FROM attempts WHERE id=?", site.attempt) == score


def test_friend_takes_a_shared_paper(site, builder, browser):
    paper, link = builder(5, 20)
    theirs = browser.new_context(viewport=builder.page.viewport_size)
    theirs.set_default_timeout(10_000)
    page = theirs.new_page()
    page.goto(link)
    expect(page.get_by_role("link", name="Sign in to take this paper")).to_be_visible()
    assert theirs.request.post(site.origin + "/test-login", data={"name": "Friend"}, headers={"origin": site.origin}).ok
    page.goto(link)
    page.get_by_role("button", name="Take this paper").click()
    page.wait_for_selector(".q")
    keys = {q: a for q, a in site.bank.execute(f"SELECT id, answer FROM questions WHERE id IN ({','.join(str(r[0]) for r in site.in_paper(paper))})")}
    for r in site.in_paper(paper):
        give(page, keys[r[0]])
        page.locator("[data-do=next]").click()
    page.keyboard.press("Escape")
    submit(page)
    expect(page.locator("[data-score]")).to_have_text("20")
    builder.page.goto(site.origin + "/papers")
    assert "20 of 20" not in builder.page.locator("main").inner_text()
    theirs.close()


def test_signed_out_cookie_and_outside_address(site, context):
    site.context = context
    site.sign_in(); site.welcome(context)
    old = [c for c in context.cookies() if c["name"] == "wp"]
    page = context.new_page()
    page.goto(site.origin + "/you")
    page.get_by_role("button", name="Sign out").click()
    page.wait_for_url(site.origin + "/")
    context.add_cookies([{k: c[k] for k in ("name", "value", "domain", "path")} for c in old])
    assert context.request.get(site.origin + "/api/me").status == 401
    context.clear_cookies(); site.sign_in()
    for bad in ("//example.com", "https://example.com", "/\\example.com"):
        r = context.request.get(site.origin + "/sign-in", params={"next": bad}, max_redirects=0)
        assert "example.com" not in r.headers.get("location", "") and r.status in (200, 303), json.dumps([bad, r.status, r.headers.get("location")])
