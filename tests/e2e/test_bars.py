"""The bars at the bottom of a phone, while the browser's own bar comes and goes.

A browser with a gesture area gives pages a bottom inset. It is 0 while the browser's bar shows and grows to its full
size as that bar slides away, together with the height of the page. Chromium's debugging protocol can set both.
"""
import pytest
from test_papers import people  # noqa: F401

FULL = 34
BAR = """sel => { const b = document.querySelector(sel), r = b.getBoundingClientRect(), c = [...b.querySelectorAll('a, button')].filter(e => e.checkVisibility()).at(-1).getBoundingClientRect();
  return { height: r.height, page: document.documentElement.scrollHeight, content: innerHeight - c.bottom, reaches: r.bottom >= innerHeight - 0.5 }; }"""


def pages(s):
    """Each bar, on a page long enough to scroll."""
    s.open("/papers")
    yield "tabs", ".tabs"
    s.new_paper()
    yield "builder", ".builder-foot"
    s.start()
    while not s.page.locator(".opt").count(): s.page.locator("[data-do=next]").click()
    s.page.locator(".opt").first.click(); s.page.wait_for_selector("[data-feedback]"); s.page.wait_for_timeout(300)
    yield "practice", ".practice-foot"
    s.begin(5)
    yield "exam", ".exam-buttons"
    s.page.click("[data-do=map]")
    yield "all questions", ".exam-map-foot"


def test_bars_keep_their_size_when_the_browsers_bar_moves(people):  # noqa: F811
    s = people(width=390)
    page, tool = s.page, s.page.context.new_cdp_session(s.page)

    def inset(now):
        tool.send("Emulation.setSafeAreaInsetsOverride", {"insets": {"bottom": now, "bottomMax": FULL}})
        page.set_viewport_size({"width": 390, "height": 730 + now * 2})
        page.wait_for_timeout(120)

    wrong = []
    for name, bar in pages(s):
        inset(0)
        page.evaluate("scrollTo(0, 60)")
        shown = page.evaluate(BAR, bar)
        inset(FULL // 2)
        halfway = page.evaluate(BAR, bar)
        inset(FULL)
        hidden = page.evaluate(BAR, bar)
        if not shown["height"] == halfway["height"] == hidden["height"]: wrong.append((name, "changes height", shown["height"], halfway["height"], hidden["height"]))
        if name in ("tabs", "builder", "practice") and not shown["page"] == halfway["page"] == hidden["page"]: wrong.append((name, "changes the length of the page", shown["page"], hidden["page"]))
        # The buttons stay clear of the gesture area, by exactly its size.
        if abs(hidden["content"] - shown["content"] - FULL) > 1 or abs(halfway["content"] - shown["content"] - FULL // 2) > 1: wrong.append((name, "buttons not clear of the gesture area", shown["content"], halfway["content"], hidden["content"]))
        if name != "builder" and not (shown["reaches"] and halfway["reaches"] and hidden["reaches"]): wrong.append((name, "leaves a gap below", shown, hidden))
    assert not wrong, "\n".join(map(str, wrong))


@pytest.mark.parametrize("path", ["/papers", "/you"])
def test_phones_without_an_inset_get_no_extra_space(people, path):  # noqa: F811
    s = people(width=390)
    s.open(path)
    s.page.evaluate("scrollTo(0, 1e6)")
    gap = s.page.evaluate("document.querySelector('.tabs').getBoundingClientRect().top - Math.max(...[...document.querySelectorAll('main .page *')].filter(e => e.checkVisibility()).map(e => e.getBoundingClientRect().bottom))")
    assert 20 <= gap <= 50


def test_exam_buttons_sit_on_the_bottom_edge(people):  # noqa: F811
    s = people(width=390)
    s.begin(5)
    bottom = s.page.evaluate("innerHeight - document.querySelector('.exam-next').getBoundingClientRect().bottom")
    assert 8 <= bottom <= 16
    extra = s.page.evaluate("document.documentElement.scrollHeight - Math.max(innerHeight, document.querySelector('.exam').getBoundingClientRect().height)")
    assert extra < 1, "the bar must not make the page longer than the question"
