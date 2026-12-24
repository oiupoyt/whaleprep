"""Papers, results and the account page. The first eight tests are the plan's."""
import itertools
import re
from types import SimpleNamespace
from urllib.parse import unquote

import pytest
from conftest import ROOT, Student
from mock_papers import PaperSite
from playwright.sync_api import expect
from real import BINARY
from real_papers import RealPaperSite

mock_only = pytest.mark.skipif(bool(BINARY), reason="sets up a case the real server cannot be put in from here")


class Person(Student):
    def __init__(self, server, page, name):
        super().__init__(server, page)
        self.name, self.cookie = name, server.join(page, name)

    def click(self, name): self.page.get_by_role("button", name=name, exact=True).first.click()

    # Building
    def new_paper(self): self.open("/papers/new"); self.page.wait_for_selector("[data-match]:not(:empty)")
    def pick_unit(self, name): self.page.get_by_role("checkbox", name=re.compile(rf"^{name}\b")).check()
    def build(self, count, minutes, difficulty=(), unseen=False):
        self.new_paper()
        self.page.get_by_label("Questions", exact=True).fill(str(count))
        self.page.get_by_label("Minutes", exact=True).fill(str(minutes))
        for d in difficulty: self.page.get_by_role("checkbox", name=d).check()
        if unseen: self.page.get_by_role("checkbox", name="Only questions I have not tried yet").check()
        self.click("Make this paper")
        self.page.wait_for_selector("[data-ready]:visible")
        return list(self.server.papers.values())[-1]
    def begin(self, count=10): self.build(count, 20); self.click("Start now"); self.page.wait_for_selector(".q")
    def open_real_paper(self):
        self.open("/papers")
        self.page.get_by_text("22 January, morning shift").click()
        self.click("Begin this paper")
        self.page.wait_for_selector(".q")
    def palette_groups(self): return self.page.locator(".exam-groups h3").all_inner_texts()

    # Taking
    def finish(self, right=1, wrong=0):
        for i in range(right + wrong):
            number = self.page.locator(".q-number input")
            if number.count(): number.fill("2.48" if i < right else "7")
            else: self.page.click(f".opt[data-value={'B' if i < right else 'A'}]")
            self.click("Save and next")
        self.click("Submit paper")
        self.page.locator("#submit-dialog [data-do=send]").click()
        self.page.wait_for_url("**/result/**", timeout=20_000)  # a busy disk makes the server slow to store a paper
        self.page.wait_for_selector("[data-questions] details")
    def finish_exam(self, right, wrong):
        self.begin(); self.finish(right, wrong)
        return SimpleNamespace(score=self.page.locator("[data-score]").inner_text(), has_solution_for_every_question=self.every_solution)
    def finish_real_paper(self): self.open_real_paper(); self.finish()
    def every_solution(self):
        rows = self.page.locator("[data-questions] details")
        for row in rows.all():
            row.locator("summary").click()
            expect(row.get_by_text("FIXTURE-SOLUTION")).to_be_visible()
        return rows.count() == 10
    def share_paper(self):
        self.finish_exam(right=1, wrong=0)
        return self.page.locator("[data-share]").input_value().removeprefix(self.server.origin)

    # The account
    def delete_account(self): self.click("Delete my account"); self.click("Continue"); self.page.get_by_label("Type DELETE to confirm").fill("DELETE"); self.click("Delete everything")
    def expect_url(self, path): self.page.wait_for_url(self.server.origin + path)
    def old_cookie_fails(self):
        self.page.context.add_cookies([{"name": "wp", "value": self.cookie, "url": self.server.origin}])
        self.open("/you")
        return "/sign-in" in self.page.url


@pytest.fixture
def people(tab, request):
    servers = []

    def person(name="Asha", server=None, width=None):
        server = server or (RealPaperSite() if BINARY else PaperSite())
        servers.append(server)
        width = width or (request.getfixturevalue("width") if "width" in request.fixturenames else 1440)
        page = tab(server.origin + "/healthz", width, 844 if width < 900 else 900)
        page.context.route("**/static/qimg/**", lambda r: r.fulfill(path=str(ROOT / "tests/e2e/figure.webp")))
        return Person(server, page, name)
    yield person
    for s in set(servers):
        s.close()


@pytest.fixture
def student(people): return people()


@pytest.fixture
def new_student(people): return people()


@pytest.fixture
def friend(people, student): return people("Friend", student.server)


def test_builder_sends_every_choice(student): p = student.build(count=40, minutes=50, difficulty=["Hard", "Medium"], unseen=False); assert (p.questions, p.minutes) == (40, 50)
def test_live_count(student): student.open("/papers/new"); student.pick_unit("Unit 1"); student.expect_text("25 questions match")
def test_real_paper(student): student.open_real_paper(); assert student.palette_groups() == ["Physics", "Chemistry", "Maths"]
def test_result(student): r = student.finish_exam(right=3, wrong=2); assert r.score == "10"; assert r.has_solution_for_every_question()
def test_unmarked_question_is_labelled(student): student.finish_real_paper(); student.expect_text("Not marked")
def test_shared_paper(student, friend): url = student.share_paper(); friend.open(url); friend.click("Take this paper"); friend.finish(); friend.expect_heading("Your result")
def test_delete_account(student): student.open("/you"); student.delete_account(); student.expect_url("/"); assert student.old_cookie_fails()
def test_history_empty(new_student): new_student.open("/papers"); new_student.expect_text("Papers you finish appear here")


def sideways(page): return page.evaluate("document.documentElement.scrollWidth - innerWidth")


# ---- Building ----

def test_every_choice_reaches_the_server(student):
    student.new_paper()
    student.pick_unit("Unit 3"); student.pick_unit("Chemical Thermodynamics")
    student.page.get_by_role("checkbox", name="2024").check()
    student.page.get_by_role("checkbox", name="Only questions I have not tried yet").check()
    student.page.get_by_role("checkbox", name="Easy").check()
    student.page.get_by_label("Questions", exact=True).fill("5")
    student.click("Make this paper")
    student.page.wait_for_selector("[data-ready]:visible")
    assert student.server.posts[-1] == ("/api/papers", {"units": [3, 4], "count": 5, "minutes": 60, "difficulty": ["Easy"], "years": [2024], "unseen_only": True})


def test_too_few_says_so_and_offers_the_most(student):
    student.new_paper()
    student.pick_unit("Unit 1")
    student.expect_text("25 questions match, and you asked for 30.")
    student.click("Make this paper")
    assert student.server.papers == {}
    student.click("Use 25")
    assert student.page.get_by_label("Questions", exact=True).input_value() == "25"
    student.click("Make this paper")
    student.page.wait_for_selector("[data-ready]:visible")
    assert list(student.server.papers.values())[-1].questions == 25


def test_out_of_range_numbers_are_explained(student):
    student.new_paper()
    student.page.get_by_label("Questions", exact=True).fill("4")
    student.page.get_by_label("Minutes", exact=True).fill("500")
    student.click("Make this paper")
    student.expect_text("Choose between 5 and 90 questions")
    student.expect_text("Choose between 5 and 180 minutes")
    assert student.server.papers == {}


def test_the_number_beside_a_chapter_is_explained(student):
    student.new_paper()
    student.expect_text("The number beside a chapter is how many questions we have.")


def test_pages_share_one_left_edge(student):
    student.finish_exam(right=1, wrong=0)
    result = student.page.url.removeprefix(student.server.origin)
    edges = {}
    for path in ("/", "/practice", "/papers", "/papers/new", "/mistakes", "/you", "/privacy", "/terms", result):
        student.open(path)
        edges[path] = round(student.page.locator("h1").first.bounding_box()["x"])
    assert len(set(edges.values())) == 1, edges


def test_whole_subject_in_one_tap(student):
    student.new_paper()
    student.page.get_by_role("checkbox", name="All of Chemistry").check()
    student.expect_text("50 questions match")
    assert student.page.get_by_role("checkbox", name=re.compile("^Unit 3")).is_checked()
    student.page.get_by_role("checkbox", name=re.compile("^Unit 3")).uncheck()
    student.expect_text("25 questions match")
    assert not student.page.get_by_role("checkbox", name="All of Chemistry").is_checked()


def test_an_old_count_never_replaces_a_new_one(student):
    student.new_paper()
    slow = itertools.count()
    student.page.route("**/api/papers/count", lambda r: (student.page.wait_for_timeout(900) if next(slow) == 0 else None, r.continue_()))
    student.pick_unit("Unit 1"); student.page.wait_for_timeout(350)
    student.pick_unit("Unit 2")
    student.expect_text("50 questions match")
    student.page.wait_for_timeout(1000)
    student.expect_text("50 questions match")


def test_count_that_fails_says_so(student):
    student.new_paper()
    student.server.fail = 500
    student.pick_unit("Unit 1")
    student.expect_text("Could not count the questions.")


def test_a_refusal_is_passed_on(student):
    student.new_paper()
    student.page.route("**/api/papers**", lambda r: r.fulfill(status=429, json={"error": "That is a lot at once. Wait a minute and try again.", "code": "busy"}))
    student.click("Make this paper")
    student.expect_text("That is a lot at once. Wait a minute and try again. Nothing was made.")


def test_a_made_paper_can_be_shared_before_starting(student):
    student.build(10, 20)
    assert student.page.locator("[data-share]").input_value() == f"{student.server.origin}/s/{list(student.server.papers.values())[-1].share}"
    assert student.server.attempts == {}


# ---- Papers ----

def test_unfinished_paper_can_be_carried_on(student):
    student.begin(); student.open("/papers")
    student.page.get_by_role("link", name="Carry on").click()
    student.page.wait_for_selector(".q")


def test_missing_and_unmarked_questions_are_stated(student):
    student.open("/papers")
    assert not student.page.get_by_role("button", name="Begin this paper").is_visible()
    assert "JEE Main 2025" not in student.page.locator(".year").first.inner_text()
    student.page.get_by_text("22 January, morning shift").click()
    student.expect_text("1 question is not marked, because we could not check the answer.")
    student.expect_text("The 3-hour clock starts as soon as you begin.")
    student.page.get_by_text("2024", exact=True).click()
    student.page.get_by_text("31 January, evening shift").click()
    student.expect_text(re.compile(r"\d+ of 90 questions available\."))


def test_finished_paper_is_listed(student):
    student.finish_exam(right=2, wrong=1); student.open("/papers")
    student.expect_text("7 of 40")
    student.page.locator("[data-past] a").first.click()
    student.expect_heading("Your result")


def test_shared_page_signed_out(student, friend):
    url = student.share_paper()
    student.server.leave(friend)
    friend.open(url)
    assert unquote(friend.page.get_by_role("link", name="Sign in to take this paper").get_attribute("href")) == f"/sign-in?next={url}"
    assert "FIXTURE" not in friend.page.content()


# ---- Result ----

def test_next_actions_start_practice(student):
    student.finish_exam(right=0, wrong=3)
    assert 1 <= student.page.locator("[data-actions] form").count() <= 3
    student.page.locator("[data-actions] button").first.click()
    student.page.wait_for_selector(".practice .q")


def test_result_filters(student):
    student.finish_exam(right=3, wrong=2)
    rows = student.page.locator("[data-questions] details:visible")
    for name, n in [("Wrong 2", 2), ("Right 3", 3), ("Not answered 5", 5), ("All 10", 10)]:
        student.click(name)
        expect(rows).to_have_count(n)


def test_result_words(student):
    student.finish_exam(right=1, wrong=1)
    rows = student.page.locator("[data-questions] details")
    for i, words in enumerate(["Correct.", re.compile(r"Not quite\. The answer is (B|2\.48)\."), re.compile(r"You left this blank\. The answer is (B|2\.48)\.")]):
        rows.nth(i).locator("summary").click()
        expect(rows.nth(i)).to_contain_text(words)


@mock_only
def test_a_dropped_question_shows_no_missing_answer(student):
    student.finish_exam(right=0, wrong=1)
    made = student.server.result
    def dropped(a):
        r = made(a)
        for i in (0, 1): r["data"]["questions"][i].update(answer=None, stem="<p>This question is no longer available.</p>", options=[], solution="")
        return r
    student.server.result = dropped
    student.page.reload()
    rows = student.page.locator("[data-questions] details")
    for i, words in enumerate(["Not quite.", "You left this blank."]):
        rows.nth(i).locator("summary").click()
        expect(rows.nth(i)).to_contain_text(words)
        assert "null" not in rows.nth(i).inner_text()


@mock_only
def test_a_corrected_answer_is_explained(student):
    student.finish_exam(right=1, wrong=1)
    made = student.server.result
    def corrected(a):
        r = made(a)
        for i, now in ((0, "C"), (1, "A")): r["data"]["questions"][i].update(kind="mcq", options=["1", "2", "3", "4"], value="BA"[i], answer=now)
        return r
    student.server.result = corrected
    student.page.reload()
    rows = student.page.locator("[data-questions] details")
    for i, now in enumerate("CA"):
        rows.nth(i).locator("summary").click()
        expect(rows.nth(i)).to_contain_text(f"The answer is now {now}.")
        expect(rows.nth(i)).to_contain_text("The answer to this question was corrected after you sat this paper. Your score has not changed.")
    rows.nth(2).locator("summary").click()
    assert "corrected" not in rows.nth(2).inner_text()


def test_late_answers_are_mentioned_once(student):
    student.finish_exam(right=1, wrong=0)
    attempt = student.page.url.split("/")[-1]
    student.page.evaluate("a => sessionStorage.setItem('wp-exam-late', JSON.stringify({ attempt: a, late: 2 }))", attempt)
    student.page.reload()
    student.expect_text("2 answers did not reach us in time, so they do not count.")
    student.page.reload()
    student.page.wait_for_selector("[data-questions] details")
    assert not student.page.get_by_text("did not reach us").is_visible()


def test_answers_left_on_the_device_are_counted_and_cleared(student):
    student.finish_exam(right=1, wrong=0)
    attempt = student.page.url.split("/")[-1]
    ids, given = student.page.evaluate("(q => [q.map(x => x.id), q[0].value])(JSON.parse(document.querySelector('#result-data').textContent).questions)")
    keep = """([a, q, value]) => localStorage.setItem(`wp-exam:${a}:${q}`, JSON.stringify({ value, marked: false, ms: 0, seq: 9 }))"""
    for q, value in [(ids[0], given), (ids[1], "C"), (ids[2], "D")]: student.page.evaluate(keep, [attempt, q, value])
    student.page.evaluate(keep, ["other", 1, "A"])
    student.page.reload()
    student.expect_text("2 answers did not reach us in time, so they do not count.")
    assert student.page.evaluate("Object.keys(localStorage).filter(k => k.startsWith('wp-exam:'))") == ["wp-exam:other:1"]


# ---- Account ----

def test_deleting_takes_two_steps(student):
    page = student.page
    student.open("/you"); student.click("Delete my account")
    last, word = page.get_by_role("button", name="Delete everything"), page.get_by_label("Type DELETE to confirm")
    expect(last).to_be_hidden(); expect(word).to_be_hidden()
    student.click("Continue")
    expect(word).to_be_focused(); expect(last).to_be_disabled()
    for wrong in ("", "DELET", "yes"):
        word.fill(wrong); expect(last).to_be_disabled(); word.press("Enter")
        assert page.url.endswith("/you")
    word.fill(" delete "); expect(last).to_be_enabled()
    page.keyboard.press("Escape")
    student.click("Delete my account")
    expect(last).to_be_hidden(); student.click("Continue"); expect(word).to_have_value("")


def test_deleting_can_be_called_off(student):
    student.open("/you"); student.click("Delete my account"); student.click("Keep my account")
    assert student.server.deleted == []


def test_deleting_clears_this_device(student):
    student.open("/you")
    student.page.evaluate("localStorage.setItem('wp-exam:a:1', 'x'); localStorage.setItem('other', 'y')")
    student.delete_account(); student.expect_url("/")
    assert student.page.evaluate("Object.keys(localStorage)") == ["other"]


def test_a_failed_delete_keeps_unsent_answers(student):
    student.open("/you")
    student.page.evaluate("localStorage.setItem('wp-exam:a:1', 'x')")
    student.page.route("**/account/delete", lambda r: r.fulfill(status=500, body="Something went wrong"))
    student.delete_account()
    student.page.wait_for_url("**/account/delete")
    student.open("/you")
    assert student.page.evaluate("localStorage.getItem('wp-exam:a:1')") == "x"


def test_goal_and_theme(student):
    student.open("/you")
    student.page.get_by_label("Days a week").select_option("3")
    student.click("Save goal")
    assert student.server.goal == 3
    student.page.get_by_label("Dark").check()
    expect(student.page.locator("html")).to_have_attribute("data-theme", "dark")
    student.page.wait_for_timeout(200)
    assert student.server.theme == "dark"


def test_letter_keys_can_be_turned_off(student):
    student.open("/you")
    box = student.page.get_by_role("checkbox", name="Answer with letter and number keys")
    assert box.is_checked()
    with student.page.expect_response("**/api/keys"): box.uncheck()
    student.page.reload()
    assert not box.is_checked()
    student.begin()
    option = student.page.locator(".opt[data-value=B]")
    for key in ("b", "2"): student.press(key)
    student.page.wait_for_timeout(200)
    assert option.get_attribute("aria-pressed") == "false"
    student.expect_text("Keyboard: arrow keys move.")
    here = student.page.locator(".q-name").inner_text()
    student.press("ArrowRight")
    expect(student.page.locator(".q-name")).not_to_have_text(here)
    student.open("/practice"); student.page.get_by_role("button", name="Unit 2").click(); student.page.wait_for_selector(".q")
    while not student.page.locator(".opt").count(): student.page.locator("[data-do=next]").click()
    student.press("b"); student.page.wait_for_timeout(300)
    assert student.page.locator("[data-feedback]").count() == 0
    student.expect_text("Keyboard: Enter moves on once you have answered.")


def test_a_setting_that_does_not_save_goes_back(student):
    student.open("/you")
    student.server.fail = 500
    box = student.page.get_by_role("checkbox", name="Answer with letter and number keys")
    box.click()
    student.expect_text("That did not save. Try again.")
    assert box.is_checked()


def test_choices_made_before_the_script_loads_are_kept(student):
    student.page.route("**/static/js/you.js", lambda r: (student.page.wait_for_timeout(700), r.continue_()))
    student.page.goto(student.server.origin + "/you", wait_until="commit")
    student.page.get_by_label("Dark", exact=True).check()
    with student.page.expect_response("**/api/keys"):
        student.page.get_by_role("checkbox", name="Answer with letter and number keys").uncheck()
    student.page.wait_for_function("document.documentElement.dataset.theme === 'dark'")
    student.page.wait_for_timeout(300)
    assert student.server.theme == "dark"
    student.page.unroute("**/static/js/you.js"); student.page.reload()
    assert not student.page.get_by_role("checkbox", name="Answer with letter and number keys").is_checked()


def test_theme_switch_is_saved_to_the_account(student):
    student.open("/papers")
    student.page.locator("[data-theme-switch]").click()
    student.page.wait_for_timeout(200)
    assert student.server.theme == "dark"


def test_sign_out(student):
    student.open("/you"); student.click("Sign out"); student.expect_url("/"); assert student.old_cookie_fails()


def test_privacy_names_what_is_stored(student):
    student.open("/privacy")
    text = student.page.locator("main").inner_text().lower()
    for word in ("class", "name", "email", "google account id", "answers", "delete", "within 30 days", "kat@oiupoyt.space"): assert word in text
    assert "email form" not in text and "[" not in text
    assert student.page.get_by_role("link", name="kat@oiupoyt.space").get_attribute("href") == "mailto:kat@oiupoyt.space"


@pytest.mark.parametrize("path", ["/papers", "/papers/new", "/you", "/s/share1", "/privacy", "/terms"])
def test_pages_fit(people, width, path):
    s = people(width=width)
    s.server.add_paper("Physics, Chemistry and Maths, 10 questions", 20, s.server.bank()[:10])
    s.open(path); s.page.wait_for_timeout(300)
    assert sideways(s.page) <= 0


def test_result_fits(people, width):
    s = people(width=width)
    s.open(f"/result/{s.server.finished(s)}"); s.page.wait_for_selector("[data-questions] details")
    for i in (0, 1, 2, 21): s.page.locator("[data-questions] details").nth(i).locator("summary").click()
    s.page.wait_for_timeout(300)
    assert sideways(s.page) <= 0
