import os

import pytest
from playwright.sync_api import expect, sync_playwright

from mock import ROOT, Site
from mock_exam import ExamSite
from mock_learn import LearnSite
from real import BINARY, RealExamSite
from real_learn import RealLearnSite


@pytest.fixture(scope="session")
def browser():
    with sync_playwright() as p:
        b = getattr(p, os.environ.get("WHALEPREP_BROWSER", "chromium")).launch()
        yield b
        b.close()


@pytest.fixture
def site():
    s = Site()
    yield s
    s.close()


@pytest.fixture
def tab(browser, site):
    """tab(path, width, height) opens a page and fails the test if it logs an error."""
    contexts, problems = [], []

    def open_tab(path, width=390, height=844, **options):
        context = browser.new_context(viewport={"width": width, "height": height}, **options)
        contexts.append(context)
        context.set_default_timeout(6000)
        page = context.new_page()
        page.on("pageerror", lambda e: problems.append(str(e)))
        page.on("console", lambda m: problems.append(m.text) if m.type == "error" and "Failed to load resource" not in m.text else None)
        page.goto(path if path.startswith("http") else site.origin + path)
        return page

    open_tab.problems = problems
    yield open_tab
    for c in contexts:
        c.close()
    assert problems == []


WIDTHS = [390, 820, 1440]
LETTERS = "ABCD"


def pytest_sessionstart(session):
    """Says what is being tested, with any amount of output."""
    out = session.config.get_terminal_writer()
    if BINARY:
        bank = os.environ.get("WHALEPREP_REAL_BANK")
        out.line(f"REAL SERVER: {BINARY}", bold=True, green=True)
        out.line(f"Questions: the fixture bank{', and ' + bank + ' for test_launch and test_everything' if bank else ''}")
    else:
        out.line("STAND-IN, not the real server. Set WHALEPREP_BIN to test the real one; test_launch and test_everything are skipped.", bold=True, yellow=True)


def pytest_generate_tests(metafunc):
    chosen = any("width" in m.args[0] for m in metafunc.definition.iter_markers("parametrize"))
    if "width" in metafunc.fixturenames and not chosen:
        metafunc.parametrize("width", WIDTHS)


class Exam:
    """What a student does in the exam, so the tests read as steps."""

    def __init__(self, server, context):
        self.server, self.context, self.tabs, self.dialogs, self.problems = server, context, [], [], []
        self.page = self.new_page()

    def new_page(self):
        page = self.context.new_page()
        page.on("dialog", lambda d: (self.dialogs.append(d.message), d.accept()))
        page.on("pageerror", lambda e: self.problems.append(str(e)))
        page.on("console", lambda m: self.problems.append(m.text) if m.type == "error" and "Failed to load resource" not in m.text else None)
        page.goto(f"{self.server.origin}/exam/{self.server.attempt}")
        page.wait_for_selector(".q")
        self.tabs.append(page)
        return page

    def second_tab(self):
        other = object.__new__(Exam)
        other.__dict__ = {**self.__dict__}
        other.page = self.new_page()
        return other

    # Doing
    def wait(self, seconds): self.page.wait_for_timeout(seconds * 1000)
    def pick(self, letter): self.page.click(f".opt[data-value={letter}]")
    def press(self, key): self.page.keyboard.press(key)
    def click(self, name): self.page.get_by_role("button", name=name, exact=True).first.click()
    def answer_and_next(self, letter): self.pick(letter); self.click("Save and next")
    def go(self, number):
        if self.page.locator("[data-do=map]").is_visible(): self.click("All questions")
        self.page.locator(".exam-map .pal button").nth(number - 1).click()
    def wake(self): self.page.evaluate("document.dispatchEvent(new Event('visibilitychange'))")

    # Things going wrong
    def slow(self, ms): self.page.route("**/api/**", lambda r: (self.page.wait_for_timeout(ms), r.continue_()))
    def fail_saves(self, status): self.page.route("**/api/**", lambda r: r.fulfill(status=status, json={}))
    def offline(self, on): self.context.set_offline(on)
    def break_figures(self): self.page.route("**/static/qimg/**", lambda r: r.abort()); self.page.reload(); self.page.wait_for_selector(".q")
    def mend_figures(self):
        # The newest route wins. Removing the old one could catch a background request half way through it.
        self.page.route("**/static/qimg/**", lambda r: r.fulfill(path=str(ROOT / "tests/e2e/figure.webp")))
    def open_question_with_figure(self): self.go(3)
    def jump_to_deadline(self): self.server.advance(self.server.deadline - self.server.now() + 500); self.wake()
    def sleep_past_deadline(self): self.server.advance(self.server.deadline - self.server.now() + 600_000); self.wake()
    def drop_session(self): self.server.sign_out()
    def sign_in_again(self): self.server.sign_in()

    # Looking
    def seconds_left(self):
        h, m, s = self.page.locator("[data-clock]").inner_text().split(":")
        return int(h) * 3600 + int(m) * 60 + int(s)
    def expect_status(self, text): expect(self.page.locator("[data-status]")).to_have_text(text, timeout=8000)
    def expect_text(self, text): expect(self.page.get_by_text(text).first).to_be_visible(timeout=8000)
    def question_number(self): return int(self.page.locator(".q-name").inner_text().split(",")[0].split()[1])
    def palette(self, number): return self.page.locator(".exam-map .pal button").nth(number - 1).get_attribute("data-state")
    def stored(self, number=1):
        for t in self.tabs: expect(t.locator("[data-status]")).to_have_text("Saved", timeout=8000)
        return self.server.value(number)
    def stored_count(self): return self.server.answered()


@pytest.fixture
def exam(browser, request):
    server = RealExamSite() if BINARY else ExamSite()
    width = request.getfixturevalue("width") if "width" in request.fixturenames else 1440
    context = browser.new_context(viewport={"width": width, "height": 844 if width < 900 else 900})
    context.route("**/static/qimg/**", lambda r: r.fulfill(path=str(ROOT / "tests/e2e/figure.webp")))
    server.enter(context)
    e = Exam(server, context)
    yield e
    context.close()
    server.close()
    assert e.problems == []


class Student:
    """A student moving between the home page, practice and mistakes."""

    def __init__(self, server, page):
        self.server, self.page = server, page

    def open(self, path):
        self.page.goto(self.server.origin + path)
        return self
    def home(self): self.open("/"); self.page.wait_for_selector("#sea[data-settled]")
    def choose_class(self, name): self.page.get_by_text({"11": "Class 11", "12": "Class 12"}[name], exact=True).click()
    def choose_units(self, n):
        for i in range(n): self.page.locator("[data-unit]:visible").nth(i).click()
        self.page.get_by_role("button", name="Continue").click()
    def start(self): self.home(); self.page.get_by_role("button", name="Start 10 questions").click(); self.page.wait_for_selector(".q")
    def start_with_options(self):
        self.start()
        while not self.page.locator(".opt").count(): self.next()
    def pick(self, right=True):
        box = self.page.locator(".q-number input")
        if box.count():
            box.fill("2.48" if right else "7")
            self.page.get_by_role("button", name="Check answer").click()
        else:
            self.page.click(f".opt[data-value={'B' if right else 'A'}]")
        self.page.wait_for_selector("[data-feedback]")
    def pick_wrong(self): self.pick(right=False)
    def next(self): self.page.locator("[data-do=next]").click()
    def finish(self):
        self.next()
        while self.page.locator("[data-summary]").count() == 0:
            self.pick(); self.next()
    def practise(self, unit, right=10):
        self.pick_island(unit)
        self.page.get_by_role("button", name="Start 10 questions").click()
        self.page.wait_for_selector(".q")
        for i in range(10): self.pick(i < right); self.next()
        self.page.wait_for_selector("[data-summary]")
    def stop(self, unit): return self.page.locator(".sea-stop").filter(has=self.page.locator("xpath=self::*[starts-with(@aria-label, '%s,')]" % unit))
    def pick_island(self, unit): self.home(); self.stop(unit).click()
    def focus_island(self, unit): self.home(); self.stop(unit).focus()
    def press(self, key): self.page.keyboard.press(key)
    def stage(self, unit):
        self.home()
        label = self.stop(unit).get_attribute("aria-label").lower()
        return next(i for i, s in enumerate(["not started", "sandbar", "greenery", "hills", "lighthouse lit"]) if s in label)
    def map_names(self): self.home(); return [b.get_attribute("aria-label").split(",")[0] for b in self.page.locator(".sea-stop").all()]
    def list_names(self): self.home(); self.page.click("text=Show as list"); names = self.page.locator(".sea-table .link").all_inner_texts(); self.page.click("text=Show as map"); return names
    def expect_text(self, text): expect(self.page.get_by_text(text).first).to_be_visible(timeout=5000)
    def expect_heading(self, text): expect(self.page.get_by_role("heading", name=text, exact=True)).to_be_visible()
    def expect_solution(self): self.expect_text("FIXTURE-SOLUTION")


@pytest.fixture
def learner(tab, request):
    """learner(new=True) gives a student on a page of the width the test asks for."""
    servers = []

    def go(width=None, **options):
        server = RealLearnSite(**options) if BINARY else LearnSite(**options)
        servers.append(server)
        width = width or (request.getfixturevalue("width") if "width" in request.fixturenames else 1440)
        page = tab(server.origin + "/healthz", width, 844 if width < 900 else 900)
        page.context.route("**/static/qimg/**", lambda r: r.fulfill(path=str(ROOT / "tests/e2e/figure.webp")))
        if BINARY: server.enter(page)
        return Student(server, page)
    yield go
    for s in servers:
        s.close()


@pytest.fixture
def student(learner): return learner()


@pytest.fixture
def new_student(learner): return learner(new=True).open("/")
