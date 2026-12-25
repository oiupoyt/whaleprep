"""JEE and NEET side by side: nothing of one shows in the other. Needs WHALEPREP_BIN."""
import json
import re

import pytest
from playwright.sync_api import expect

from real import BINARY
from real_learn import RealLearnSite
from test_guest import Guest

pytestmark = pytest.mark.skipif(not BINARY, reason="needs the real server: set WHALEPREP_BIN")
SIZES = [(390, "light"), (1440, "dark")]
FITS = "document.documentElement.scrollWidth <= innerWidth"


class Member:
    """A new account, before the welcome page."""
    def __init__(self, browser, width, theme):
        self.server = RealLearnSite()
        self.context = browser.new_context(viewport={"width": width, "height": 844}, color_scheme=theme)
        self.context.set_default_timeout(10_000)
        self.page = self.context.new_page()
        self.problems = []
        self.page.on("pageerror", lambda e: self.problems.append(str(e)))
        r = self.context.request.post(self.server.origin + "/test-login", data=json.dumps({"name": "Mira"}), headers={"content-type": "application/json", "origin": self.server.origin})
        assert r.ok

    def go(self, path):
        self.page.goto(self.server.origin + path)
        return self

    def close(self):
        self.context.close()
        self.server.close()

    def map(self):
        self.go("/").page.wait_for_selector("#sea[data-settled]")

    def switch(self, exam):
        self.go("/you")
        self.page.get_by_role("radio", name=re.compile(f"^{exam}")).check()
        self.page.get_by_role("button", name="Save exam").click()
        expect(self.page.get_by_role("radio", name=re.compile(f"^{exam}"))).to_be_checked()

    def state(self):
        return self.page.evaluate("fetch('/api/me').then(r => r.json())")


@pytest.fixture(params=SIZES, ids=lambda s: f"{s[0]}-{s[1]}")
def member(browser, request):
    m = Member(browser, *request.param)
    yield m
    m.close()
    assert m.problems == []


@pytest.fixture(params=SIZES, ids=lambda s: f"{s[0]}-{s[1]}")
def guest(browser, request):
    g = Guest(browser, width=request.param[0], theme=request.param[1])
    yield g
    g.close()
    assert g.problems == []


def finish(page, wrong=True):
    """Answers every question of the session. The fixture's right answers differ, so most are wrong."""
    page.wait_for_selector(".q", state="visible")
    while page.locator("[data-card]").count():
        name = page.locator(".q-name").inner_text()
        if page.locator(".opt").count(): page.locator(".opt").nth(2).click()
        else: page.locator(".q-number input").fill("7"); page.locator("[data-check]").click()
        page.wait_for_selector("[data-feedback]")
        page.locator("[data-do=next]").click()
        page.wait_for_function("n => !document.querySelector('.q-name') || document.querySelector('.q-name').innerText !== n", arg=name)
    page.wait_for_selector("[data-summary]")


def choose_neet(m):
    page = m.go("/").page
    page.wait_for_selector("#welcome")
    expect(page.get_by_role("heading", name="Maths")).to_be_visible()
    page.get_by_role("radio", name="NEET", exact=True).check(force=True, no_wait_after=True)
    expect(page.get_by_role("heading", name="Biology")).to_be_visible()
    expect(page.get_by_role("heading", name="Maths")).to_have_count(0)


def test_neet_is_chosen_at_the_start(member):
    page = member.page
    page.goto(member.server.origin + "/")
    page.get_by_text("Class 12", exact=True).click()
    page.get_by_role("radio", name="NEET", exact=True).check(force=True, no_wait_after=True)
    expect(page.get_by_role("heading", name="Biology")).to_be_visible()
    expect(page.get_by_role("radio", name="Class 12", exact=True)).to_be_checked()
    assert page.evaluate(FITS)
    page.get_by_label("Biology Unit 1").check()
    page.get_by_role("button", name="Continue").click()
    page.wait_for_selector("#sea[data-settled]")
    expect(page.locator("[data-stop]")).to_have_text("Next stop: Biology Unit 1")
    expect(page.locator(".sea-tabs button")).to_have_text(["Physics", "Biology"])
    expect(page.locator(".exam-now")).to_contain_text("NEET")
    expect(page.get_by_role("link", name="Advanced")).to_have_count(0)
    assert page.evaluate(FITS)


def test_the_exam_can_be_chosen_by_keyboard(member):
    page = member.go("/").page
    page.get_by_role("radio", name=re.compile("^JEE")).focus()
    page.keyboard.press("ArrowRight")
    expect(page.get_by_role("heading", name="Biology")).to_be_visible()
    expect(page.get_by_role("radio", name="NEET", exact=True)).to_be_focused()


def test_a_member_keeps_two_separate_records(member):
    page = member.page
    choose_neet(member)
    page.get_by_label("Biology Unit 1").check(); page.get_by_role("button", name="Continue").click()
    page.wait_for_selector("#sea[data-settled]")
    page.get_by_role("button", name="Start practice").click(); finish(page)
    session = page.url
    expect(page.get_by_role("button", name="Do more")).to_be_visible()
    member.map()
    neet = member.state()
    assert neet["track"] == "neet" and page.locator(".boat").count() == 1

    member.switch("JEE")
    member.map()
    jee = member.state()
    expect(page.locator(".sea-tabs button")).to_have_text(["Physics", "Chemistry", "Maths"])
    assert page.locator(".boat").count() == 0 or "You have not tried" in page.locator("[data-why]").inner_text()
    data = json.loads(page.locator("#voyage-data").text_content())
    assert data["current"] is None and all(o["tries"] == 0 for o in data["islands"])
    assert jee["due"] == 0 and jee["next"]["unit_id"] < 1000
    member.go("/mistakes"); expect(page.locator("main")).not_to_contain_text("NEET")
    page.goto(session)
    page.wait_for_selector("[data-summary]")
    expect(page.get_by_role("button", name="Do more")).to_have_count(0)

    member.map()
    page.get_by_role("button", name="Start 10 questions").click(); finish(page)
    member.switch("NEET")
    member.map()
    assert member.state() == neet
    data = json.loads(page.locator("#voyage-data").text_content())
    assert data["current"] == 2101 and {o["unit_id"] for o in data["islands"]} == {2001, 2101}


def test_neet_has_no_papers_yet(member):
    page = member.page
    choose_neet(member); page.get_by_role("button", name="Skip for now").click()
    page.wait_for_selector("#sea[data-settled]")
    for path in ("/papers", "/papers/new"):
        member.go(path); expect(page.get_by_text("NEET papers are not here yet.")).to_be_visible()


def keys(page): return sorted(k for k in page.evaluate("Object.keys(localStorage)") if k.startswith("whaleprep-guest"))
def tries(page, key): return page.evaluate("k => JSON.parse(localStorage[k] || '{\"tries\":[]}').tries.map(t => t[1])", key)


def test_a_guest_keeps_two_separate_records(guest):
    page = guest.page
    guest.go("/guest"); page.wait_for_selector("#sea[data-settled]")
    page.locator("[data-exams]").get_by_role("link", name="NEET").click()
    page.wait_for_url("**/guest?exam=neet"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator(".sea-tabs button")).to_have_text(["Physics", "Biology"])
    assert page.evaluate(FITS)
    page.locator(".tabs").get_by_role("link", name="Practice").click()
    page.wait_for_url("**/guest/practice?exam=neet")
    assert page.evaluate(FITS)
    page.locator("[data-unit='2101']").click(); finish(page)
    page.get_by_role("link", name="Back to the map").click()
    page.wait_for_url("**/guest?exam=neet")
    assert keys(page) == ["whaleprep-guest-neet"] and set(tries(page, "whaleprep-guest-neet")) == {2101}

    guest.go("/guest"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator("[data-why]")).to_have_text("You have not tried this chapter yet.")
    guest.go("/guest/practice?unit=1"); finish(page)
    assert set(tries(page, "whaleprep-guest")) == {1} and set(tries(page, "whaleprep-guest-neet")) == {2101}

    guest.go("/guest?exam=neet"); page.wait_for_selector("#sea[data-settled]")
    page.get_by_role("button", name="Delete my progress").click()
    dialog = page.locator("#delete-progress")
    expect(dialog).to_contain_text("your NEET answers"); expect(dialog).to_contain_text("JEE progress stays")
    dialog.get_by_role("button", name="Delete my progress").click()
    assert tries(page, "whaleprep-guest-neet") == [] and set(tries(page, "whaleprep-guest")) == {1}


def test_guest_mistakes_stay_with_their_exam(guest):
    page = guest.page
    guest.go("/guest/practice?unit=2101"); finish(page)
    page.evaluate("() => { const k = 'whaleprep-guest-neet', s = JSON.parse(localStorage[k]); for (const r of Object.values(s.retries)) r[1] = r[2]; localStorage[k] = JSON.stringify(s); }")
    guest.go("/guest"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator("[data-mistakes-label]")).to_have_text("Mistakes")
    guest.go("/guest?exam=neet"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator("[data-mistakes-label]")).to_have_text(re.compile("to retry"))
    page.locator("[data-mistakes]").click(); page.wait_for_selector(".q", state="visible")
    expect(page.locator(".q-stem")).to_contain_text("NEET MCQ")
