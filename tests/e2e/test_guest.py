"""Practice without an account. Needs WHALEPREP_BIN."""
import re
import sqlite3
from datetime import datetime, timedelta

import pytest
from playwright.sync_api import expect

from mock import ROOT
from real import BINARY
from real_learn import RealLearnSite

pytestmark = pytest.mark.skipif(not BINARY, reason="needs the real server: set WHALEPREP_BIN")
KEY = "whaleprep-guest"
DAY = 86_400_000
START = datetime.fromisoformat("2026-12-23T12:00:00+05:30")
CHECKS = (ROOT / "tests/e2e/checks.js").read_text().split("\n", 1)[1]


class Guest:
    def __init__(self, browser, width=1440, theme="light", clock=None, init=None):
        self.server = RealLearnSite()
        height = 844 if width < 900 else 900
        self.context = browser.new_context(viewport={"width": width, "height": height}, color_scheme=theme)
        self.context.set_default_timeout(10_000)
        self.context.route("**/static/qimg/**", lambda r: r.fulfill(path=str(ROOT / "tests/e2e/figure.webp")))
        if init:
            self.context.add_init_script(init)
        self.page = self.context.new_page()
        if clock:
            self.page.clock.install(time=clock)
        self.problems = []
        self.page.on("pageerror", lambda e: self.problems.append(str(e)))
        self.page.on("console", lambda m: self.problems.append(m.text) if m.type == "error" and "Failed to load resource" not in m.text else None)

    def close(self):
        self.context.close()
        self.server.close()

    def go(self, path):
        self.page.goto(self.server.origin + path)
        return self

    def start(self, unit=1):
        self.go(f"/guest/practice?unit={unit}")
        self.page.wait_for_selector(".q")
        return self

    def answer(self, right=True):
        box = self.page.locator(".q-number input")
        if box.count():
            box.fill("2.48" if right else "7")
            self.page.get_by_role("button", name="Check answer").click()
        else:
            self.page.click(f".opt[data-value={'B' if right else 'A'}]")
        self.page.wait_for_selector("[data-feedback]")

    def next(self):
        self.page.locator("[data-do=next]").click()

    def finish(self, rights):
        for right in rights:
            self.answer(right)
            self.next()
        self.page.wait_for_selector("[data-summary]")

    def state(self):
        return self.page.evaluate(f"JSON.parse(localStorage.getItem('{KEY}'))")

    def other(self):
        page = self.context.new_page()
        page.set_default_timeout(10_000)
        page.on("pageerror", lambda e: self.problems.append(str(e)))
        page.on("console", lambda m: self.problems.append(m.text) if m.type == "error" and "Failed to load resource" not in m.text else None)
        return page

    def sideways(self):
        return self.page.evaluate("document.documentElement.scrollWidth - innerWidth")


@pytest.fixture
def guest(browser):
    made = []

    def open(width=1440, **options):
        g = Guest(browser, width=width, **options)
        made.append(g)
        return g

    yield open
    for g in made:
        g.close()
        assert g.problems == [], g.problems


def test_from_the_front_page_to_a_finished_session(guest):
    g = guest()
    g.go("/")
    link = g.page.get_by_role("link", name="Practise without an account", exact=True)
    assert link.get_attribute("href") == "/guest"
    link.click()
    g.page.wait_for_url("**/guest")
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 1")
    expect(g.page.locator("[data-why]")).to_have_text("You have not tried this chapter yet.")
    expect(g.page.locator(".voyage-next .week")).to_contain_text("0 of 5 days this week")
    assert [a.inner_text() for a in g.page.locator(".tabs a").all()] == ["Voyage", "Practice", "Papers", "Sign in"]
    expect(g.page.get_by_role("link", name="Sign in to use it on every device")).to_have_attribute("href", "/sign-in")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_url("**/guest/practice?unit=1")
    g.page.wait_for_selector(".q")
    g.finish([True] * 10)
    end = g.page.locator("[data-summary]")
    expect(end.get_by_role("heading", level=1)).to_have_text("10 of 10 right")
    assert [" ".join(c.split()) for c in end.locator("figure figcaption").all_inner_texts()] == ["Before Not started", "Now Lighthouse lit"]
    state = g.state()
    assert state["v"] == 1 and len(state["tries"]) == 10
    assert all(row[1] == 1 and row[2] is True and row[3] == 4 for row in state["tries"])
    g.page.get_by_role("link", name="Back to the map").click()
    g.page.wait_for_selector("#sea[data-settled]")
    expect(g.page.locator("[data-grew]")).to_have_text("Unit 1 is on the map.")
    expect(g.page.locator(".sea-stop[data-unit='1']")).to_have_attribute("aria-label", re.compile("lighthouse lit"))


def test_a_mistake_comes_back_the_next_day(guest):
    g = guest(clock=START)
    g.go("/guest")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_selector(".q")
    g.answer(right=False)
    expect(g.page.locator(".working")).to_contain_text("This one is back tomorrow.")
    g.next()
    g.page.get_by_role("link", name="Stop here").click()
    g.page.wait_for_selector("#sea[data-settled]")
    expect(g.page.locator("[data-mistakes]")).to_contain_text("Nothing to retry today")
    g.page.clock.set_fixed_time(START + timedelta(days=1))
    g.go("/guest")
    g.page.wait_for_selector("#sea[data-settled]")
    row = g.page.locator("[data-mistakes]")
    expect(row).to_contain_text("1 mistake to retry")
    row.click()
    g.page.wait_for_url("**/guest/practice?retry")
    g.page.wait_for_selector(".q")
    expect(g.page.locator(".practice-bar strong")).to_have_text("Mistakes")
    g.answer(right=True)
    expect(g.page.locator(".working")).to_contain_text("One more time to be sure: it is back in 3 days.")
    g.next()
    g.page.wait_for_selector("[data-summary]")
    g.page.get_by_role("link", name="Back to the map").click()
    g.page.wait_for_selector("#sea[data-settled]")
    g.page.clock.set_fixed_time(START + timedelta(days=4))
    g.go("/guest")
    g.page.wait_for_selector("#sea[data-settled]")
    row = g.page.locator("[data-mistakes]")
    expect(row).to_contain_text("1 mistake to retry")
    row.click()
    g.page.wait_for_selector(".q")
    g.answer(right=True)
    expect(g.page.locator(".working")).to_contain_text("Cleared from your mistakes.")
    g.next()
    g.page.wait_for_selector("[data-summary]")
    g.page.get_by_role("link", name="Back to the map").click()
    g.page.wait_for_selector("#sea[data-settled]")
    expect(g.page.locator("[data-mistakes]")).to_contain_text("Nothing to retry today")
    assert g.state()["retries"] == {}


def test_reload_in_the_middle_resumes_the_session(guest):
    g = guest()
    g.start()
    g.answer(right=True)
    g.next()
    g.answer(right=False)
    g.next()
    expect(g.page.locator("[data-at]")).to_have_text("3 of 10")
    g.page.reload()
    g.page.wait_for_selector(".q")
    expect(g.page.locator("[data-at]")).to_have_text("3 of 10")
    g.finish([True] * 8)
    expect(g.page.locator("[data-summary] h1")).to_have_text("9 of 10 right")


def test_a_failed_answer_is_sent_again_once(guest):
    g = guest()
    g.start()
    g.page.route("**/api/guest/mark", lambda r: r.abort())
    g.page.click(".opt[data-value=B]")
    expect(g.page.locator("[data-trouble]")).to_contain_text("Could not reach WhalePrep")
    state = g.state()
    assert state["tries"] == [] and any(open["answers"]["1"]["pending"] is True for open in state["open"].values())
    g.page.unroute("**/api/guest/mark")
    g.page.locator("[data-trouble] button").click()
    g.page.wait_for_selector("[data-feedback]")
    expect(g.page.locator("[data-feedback]")).to_contain_text("Correct.")
    g.page.wait_for_timeout(200)
    assert len(g.state()["tries"]) == 1


def test_blocked_storage_still_practises_with_a_notice(guest):
    g = guest(init="Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('blocked', 'SecurityError'); } });")
    g.go("/guest")
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 1")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_selector(".q")
    g.answer(right=True)
    expect(g.page.locator("[data-feedback]")).to_contain_text("Correct.")
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")


def test_full_storage_still_practises_with_a_notice(guest):
    g = guest(init="Storage.prototype.setItem = function () { throw new DOMException('full', 'QuotaExceededError'); };")
    g.go("/guest")
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_selector(".q")
    g.answer(right=True)
    expect(g.page.locator("[data-feedback]")).to_contain_text("Correct.")
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")


def test_corrupt_storage_still_practises_with_a_notice(guest):
    g = guest()
    g.go("/guest")
    g.page.evaluate(f"localStorage.setItem('{KEY}', 'not json')")
    g.page.reload()
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 1")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_selector(".q")
    g.answer(right=True)
    expect(g.page.locator("[data-feedback]")).to_contain_text("Correct.")


def test_corrupt_rows_still_show_the_map_with_a_notice(guest):
    g = guest()
    g.go("/guest")
    g.page.evaluate(f"localStorage.setItem('{KEY}', JSON.stringify({{v:1,tries:[null],retries:{{'1':null}},open:{{}},goal:5}}))")
    g.page.reload()
    expect(g.page.locator("[data-store-notice]")).to_have_text("This browser is not keeping your progress.")
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 1")
    expect(g.page.locator("[data-mistakes]")).to_contain_text("Nothing to retry today")


def test_delete_progress_asks_once(guest):
    g = guest()
    g.go("/guest")
    g.page.get_by_role("link", name="Start 10 questions").click()
    g.page.wait_for_selector(".q")
    g.answer(right=True)
    g.page.get_by_role("link", name="Stop here").click()
    g.page.wait_for_selector("#sea[data-settled]")
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 2")
    g.page.get_by_role("button", name="Delete my progress").click()
    dialog = g.page.locator("#delete-progress")
    expect(dialog).to_be_visible()
    dialog.get_by_role("button", name="Keep my progress").click()
    expect(dialog).to_be_hidden()
    assert g.state()["tries"] != []
    g.page.get_by_role("button", name="Delete my progress").click()
    dialog.get_by_role("button", name="Delete my progress").click()
    expect(dialog).to_be_hidden()
    expect(g.page.locator("[data-stop]")).to_have_text("Next stop: Unit 1")
    assert g.page.evaluate(f"localStorage.getItem('{KEY}')") is None
    expect(g.page.locator("[data-mistakes]")).to_contain_text("Nothing to retry today")


def test_guest_pages_links_and_signed_in_redirect(guest):
    g = guest()
    g.go("/guest")
    expect(g.page.locator(".tabs a[aria-current=page]")).to_have_text("Voyage")
    g.page.get_by_role("link", name="Practice", exact=True).click()
    g.page.wait_for_url("**/guest/practice")
    expect(g.page.get_by_role("heading", level=1)).to_have_text("Practice")
    assert g.page.get_by_role("link", name="Unit 1").get_attribute("href") == "/guest/practice?unit=1"
    expect(g.page.locator("[data-next-title]")).to_have_text("Next stop: Unit 1")
    g.page.get_by_role("link", name="Papers", exact=True).click()
    g.page.wait_for_url("**/guest/papers")
    expect(g.page.get_by_role("heading", level=1)).to_have_text("Papers")
    expect(g.page.locator("main")).to_contain_text("Papers need an account for now.")
    g.page.get_by_role("navigation", name="Main").get_by_role("link", name="Sign in", exact=True).click()
    g.page.wait_for_url("**/sign-in")
    link = g.page.get_by_role("link", name="Practise without an account", exact=True)
    assert link.get_attribute("href") == "/guest"
    r = g.context.request.post(g.server.origin + "/test-login", headers={"origin": g.server.origin}, data={"name": "Asha"})
    assert r.ok
    g.go("/guest")
    assert g.page.url == g.server.origin + "/"


def test_keyboard_uses_the_guest_pages(guest):
    g = guest()
    g.go("/guest")
    g.page.wait_for_selector("#sea[data-settled]")
    g.page.locator(".sea-stop[data-unit='2']").focus()
    g.page.keyboard.press("Enter")
    expect(g.page.locator("[data-stop]")).to_have_text("Unit 2")
    assert g.page.locator("[data-start]").get_attribute("href") == "/guest/practice?unit=2"
    g.page.locator("[data-start]").focus()
    g.page.keyboard.press("Enter")
    g.page.wait_for_url("**/guest/practice?unit=2")
    g.page.wait_for_selector(".q")
    g.page.keyboard.press("b")
    expect(g.page.locator("[data-feedback]")).to_contain_text("Correct.")
    here = g.page.locator("[data-at]").inner_text()
    g.page.keyboard.press("Enter")
    expect(g.page.locator("[data-at]")).not_to_have_text(here)
    g.page.keyboard.press("Escape")
    g.go("/guest")
    g.page.wait_for_selector("#sea[data-settled]")
    g.page.get_by_role("button", name="Delete my progress").click()
    expect(g.page.locator("#delete-progress")).to_be_visible()
    g.page.keyboard.press("Escape")
    expect(g.page.locator("#delete-progress")).to_be_hidden()
    g.page.get_by_role("link", name="Practice", exact=True).focus()
    g.page.keyboard.press("Enter")
    g.page.wait_for_url("**/guest/practice")


@pytest.mark.parametrize("theme", ["light", "dark"])
@pytest.mark.parametrize("width", [390, 1440])
def test_guest_pages_fit_and_read(guest, width, theme):
    g = guest(width=width, theme=theme)
    pages = [("/guest", "#sea[data-settled]"), ("/guest/practice", "[data-next-title]"), ("/guest/papers", "h1")]
    for path, ready in pages:
        g.go(path)
        g.page.wait_for_selector(ready)
        g.page.wait_for_timeout(150)
        assert g.sideways() <= 0, (path, g.page.evaluate(CHECKS))
        assert g.page.evaluate(CHECKS) == [], path
    g.start()
    g.page.wait_for_timeout(150)
    assert g.sideways() <= 0 and g.page.evaluate(CHECKS) == []
    g.answer(right=True)
    g.page.wait_for_timeout(150)
    assert g.sideways() <= 0 and g.page.evaluate(CHECKS) == []
    g.next()
    g.finish([True] * 9)
    g.page.wait_for_timeout(150)
    assert g.sideways() <= 0 and g.page.evaluate(CHECKS) == []
    g.go("/")
    g.page.wait_for_selector(".opt")
    g.page.wait_for_timeout(150)
    assert g.sideways() <= 0 and g.page.evaluate(CHECKS) == []


def answer_on(page, right=True):
    box = page.locator(".q-number input")
    if box.count():
        box.fill("2.48" if right else "7")
        page.get_by_role("button", name="Check answer").click()
    else:
        page.click(f".opt[data-value={'B' if right else 'A'}]")
    page.wait_for_selector("[data-feedback]")


def test_two_tabs_on_different_chapters_keep_their_answers(guest):
    g = guest()
    g.start(1)
    g.answer(right=True)
    g.next()
    other = g.other()
    other.goto(g.server.origin + "/guest/practice?unit=2")
    other.wait_for_selector(".q")
    answer_on(other, right=True)
    other.locator("[data-do=next]").click()
    assert len(g.state()["open"]) == 2
    g.answer(right=True)
    g.next()
    state = g.state()
    assert len(state["tries"]) == 3
    assert len({row[5] for row in state["tries"]}) == 2
    expect(g.page.locator("[data-at]")).to_have_text("3 of 10")
    g.page.reload()
    g.page.wait_for_selector(".q")
    expect(g.page.locator("[data-at]")).to_have_text("3 of 10")
    assert len(g.state()["open"]) == 2


def test_delete_in_another_tab_is_not_undone(guest):
    g = guest()
    g.start()
    g.answer(right=True)
    g.next()
    other = g.other()
    other.goto(g.server.origin + "/guest")
    other.wait_for_selector("#sea[data-settled]")
    other.get_by_role("button", name="Delete my progress").click()
    other.locator("#delete-progress [data-confirm]").click()
    expect(other.locator("#delete-progress")).to_be_hidden()
    assert other.evaluate(f"localStorage.getItem('{KEY}')") is None
    box = g.page.locator(".q-number input")
    if box.count():
        box.fill("7")
        g.page.get_by_role("button", name="Check answer").click()
    else:
        g.page.click(".opt[data-value=A]")
    expect(g.page.locator("[data-trouble]")).to_contain_text("deleted in another tab")
    assert g.page.locator("[data-feedback]").count() == 0
    assert g.state() is None


def test_a_retry_drops_questions_no_longer_in_practice(guest):
    g = guest()
    g.go("/guest")
    g.page.evaluate(f"localStorage.setItem('{KEY}', JSON.stringify({{v:1,tries:[],retries:{{'1':[0,0,0],'2':[0,0,0]}},open:{{}},goal:5}}))")
    bank = sqlite3.connect(g.server.bank_file)
    bank.execute("UPDATE questions SET in_syllabus=0 WHERE id=1")
    bank.commit()
    bank.close()
    g.go("/guest/practice?retry")
    g.page.wait_for_selector(".q")
    state = g.state()
    assert "1" not in state["retries"] and "2" in state["retries"]
