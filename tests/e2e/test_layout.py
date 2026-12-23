"""Monitors: pages use the width they have, names stay on one line, and the left edge is the same."""
import pytest
from playwright.sync_api import expect
from real import BINARY
from test_papers import people  # noqa: F401

LINES = """sel => [...document.querySelectorAll(sel)].filter(e => e.checkVisibility()).filter(e => { const r = document.createRange(); r.selectNodeContents(e); return new Set([...r.getClientRects()].map(x => Math.round(x.top / 8))).size > 1; }).map(e => e.textContent.trim())"""


def used(page):
    """How far to the right the page's content reaches, as a share of the room beside the menu."""
    return page.evaluate("""() => { const m = document.querySelector('main').getBoundingClientRect(), right = Math.max(...[...document.querySelectorAll('main .page *')].filter(e => e.checkVisibility()).map(e => e.getBoundingClientRect().right));
      return (right - m.left) / m.width; }""")


@pytest.mark.parametrize("width", [1440, 1920])
def test_pages_use_a_wide_screen(people, width):  # noqa: F811
    s = people(width=width)
    s.finish_exam(right=1, wrong=2)
    result = s.page.url.removeprefix(s.server.origin)
    for path in ("/papers", "/papers/new", "/you", "/practice", result):
        s.open(path)
        assert used(s.page) > 0.8, (path, used(s.page))
        assert s.page.evaluate("document.documentElement.scrollWidth <= innerWidth"), path


def test_chapter_names_stay_on_one_line_when_there_is_room(people):  # noqa: F811
    s = people(width=1920)
    s.new_paper()
    assert s.page.evaluate(LINES, ".builder .subjects .pickbox span") == []
    s.open("/practice")
    assert s.page.evaluate(LINES, ".subjects .row b") == []


@pytest.mark.parametrize("width", [900, 1024, 1180, 1280])
def test_builder_settings_do_not_overlap(people, width):  # noqa: F811
    s = people(width=width)
    s.page.set_viewport_size({"width": width, "height": 700})
    s.new_paper()
    parts = [s.page.locator(sel).bounding_box() for sel in (".builder-hard .pickbox:last-child", ".builder-new")]
    a, b = parts
    assert a["x"] + a["width"] <= b["x"] or a["y"] + a["height"] <= b["y"], parts


def test_the_solution_sits_beside_the_question(people):  # noqa: F811
    s = people(width=1440)
    s.finish_exam(right=1, wrong=1)
    s.page.locator("[data-questions] summary").first.click()
    card = s.page.locator("[data-questions] .q").first
    stem, working = card.locator(".q-stem").bounding_box(), card.locator(".working").bounding_box()
    assert working["x"] >= stem["x"] + stem["width"] and abs(working["y"] - stem["y"]) < 60


def test_the_question_does_not_move_when_it_is_answered(people):  # noqa: F811
    s = people(width=1440)
    s.start()
    while not s.page.locator(".opt").count(): s.page.locator("[data-do=next]").click()
    before = s.page.locator(".opt").first.bounding_box()
    s.page.locator(".opt").first.click(); s.page.wait_for_selector("[data-feedback]"); s.page.wait_for_timeout(300)
    after, working = s.page.locator(".opt").first.bounding_box(), s.page.locator(".working").bounding_box()
    assert after["x"] == before["x"] and after["width"] == before["width"] and working["x"] > after["x"]
    assert working["y"] < 400


@pytest.mark.parametrize("width", [390, 1440])
def test_theme_switch_is_a_symbol_that_says_what_it_does(people, width):  # noqa: F811
    s = people(width=width)
    s.open("/you")
    switch = s.page.get_by_role("button", name="Use dark theme", exact=True)
    box = switch.bounding_box()
    assert box["width"] >= 44 and box["height"] >= 44 and switch.locator("svg").count() == 2
    switch.click()
    expect(s.page.get_by_role("button", name="Use light theme", exact=True)).to_be_visible()
    s.page.reload()
    expect(s.page.get_by_role("button", name="Use light theme", exact=True)).to_be_visible()
    assert s.page.get_by_role("button", name="Use dark theme").count() == 0
