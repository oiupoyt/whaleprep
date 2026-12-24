"""JEE Advanced practice: questions with several right answers, and a map of its own. Needs WHALEPREP_BIN."""
import pytest
from playwright.sync_api import expect

from real import BINARY
from test_guest import Guest

pytestmark = pytest.mark.skipif(not BINARY, reason="needs the real server: set WHALEPREP_BIN")


@pytest.fixture(params=[390, 1440])
def page(browser, request):
    guest = Guest(browser, width=request.param)
    guest.page.at = lambda path: guest.go(path)
    yield guest.page
    guest.close()
    assert guest.problems == []


def several(page):
    """Opens the fixture's question whose answers are A, B and D."""
    page.at("/guest/practice?unit=1001"); page.wait_for_selector(".q", state="visible")
    for n in (1, 2, 3):
        expect(page.locator(".q-name")).to_contain_text(f"Question {n},")
        if page.locator(".q-many").count(): return
        page.locator("[data-do=next]").click()
    raise AssertionError("the question was not in the session")


def option(page, letter): return page.locator(f".opt[data-value={letter}]")


@pytest.mark.parametrize("picks, verdict, marks", [
    ("ABD", "Correct.", {"A": "Correct", "B": "Correct", "D": "Correct"}),
    ("AD", "Partly right. The answers are A, B and D.", {"A": "Correct", "B": "Also correct", "D": "Correct"}),
    ("AC", "Not quite. The answers are A, B and D.", {"A": "Correct", "B": "Also correct", "C": "Your answer", "D": "Also correct"}),
])
def test_several_right_answers(page, picks, verdict, marks):
    several(page)
    expect(page.get_by_text("One or more answers are right.")).to_be_visible()
    for letter in picks: option(page, letter).click()
    expect(page.locator(".opt[aria-pressed=true]")).to_have_count(len(picks))
    page.locator("[data-check]").click()
    expect(page.locator("[data-feedback]")).to_contain_text(verdict)
    expect(page.locator("[data-feedback]")).to_contain_text("There is no worked solution")
    for letter in "ABCD": expect(option(page, letter).locator("> b")).to_have_text([marks[letter]] if letter in marks else [])


def test_a_pick_can_be_taken_back_and_nothing_is_marked_early(page):
    several(page)
    option(page, "C").click(); option(page, "C").click()
    expect(page.locator("[data-do=next]")).to_have_text("Skip")
    page.locator("[data-check]").click()
    expect(page.get_by_text("Pick at least one answer.")).to_be_visible()
    option(page, "A").click()
    expect(page.locator("[data-do=next]")).to_have_text("Check")
    assert page.locator("[data-feedback]").count() == 0


def test_several_answers_by_keyboard(page):
    several(page)
    page.locator("h1").focus()
    for key in ("a", "b", "c", "c", "d"): page.keyboard.press(key)
    expect(page.locator(".opt[aria-pressed=true]")).to_have_count(3)
    page.keyboard.press("Enter")
    expect(page.locator("[data-feedback]")).to_contain_text("Correct.")


def test_the_switch_changes_the_map_and_stays(page):
    page.at("/guest"); page.wait_for_selector("#sea[data-settled]")
    switch = page.locator("[data-exams]")
    expect(switch.get_by_role("link", name="JEE Main")).to_have_attribute("aria-current", "page")
    switch.get_by_role("link", name="Advanced").click()
    page.wait_for_url("**/guest?exam=advanced"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator(".sea-count")).to_have_text("0 of 1 islands lit")
    page.locator(".tabs").get_by_role("link", name="Practice").click()
    page.wait_for_url("**/guest/practice?exam=advanced")
    expect(page.locator("[data-unit]")).to_have_count(2)


def test_main_progress_does_not_move(page):
    several(page)
    option(page, "C").click(); page.locator("[data-check]").click(); page.wait_for_selector("[data-feedback]")
    page.at("/guest?exam=advanced"); page.wait_for_selector("#sea[data-settled]")
    assert page.locator(".boat").count() == 1
    page.at("/guest"); page.wait_for_selector("#sea[data-settled]")
    expect(page.locator("[data-why]")).to_have_text("You have not tried this chapter yet.")


@pytest.mark.parametrize("path", ["/guest?exam=advanced", "/guest/practice?exam=advanced"])
def test_pages_fit(page, path):
    page.at(path); page.wait_for_selector("h1, .sea-title")
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
