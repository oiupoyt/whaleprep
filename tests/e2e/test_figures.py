"""Figures from NTA's papers are credited wherever a question is shown; other figures are not."""
import pytest
from playwright.sync_api import expect
from real import BINARY
from test_papers import people  # noqa: F401

pytestmark = pytest.mark.skipif(bool(BINARY), reason="sets its own question text")
CREDIT = "Figure: National Testing Agency, Government of India"
NTA, OTHER = '<img src="/static/qimg/nta/a.webp">', '<img src="/static/qimg/b.webp">'
PLAIN = ["one", "two", "three", "four"]


@pytest.mark.parametrize("stem, options, lines", [(f"<p>Two of them {NTA} {NTA}</p>", PLAIN, 1), ("<p>Which graph?</p>", [NTA] * 4, 1), (f"<p>Another {OTHER}</p>", [OTHER] * 4, 0)])
def test_nta_figures_are_credited_once(people, monkeypatch, stem, options, lines):  # noqa: F811
    for module in ("mock_learn", "mock_papers"):
        monkeypatch.setattr(f"{module}.STEMS", [stem] * 3)
        monkeypatch.setattr(f"{module}.OPTIONS", options)
    s = people(width=1440)
    page, credit = s.page, s.page.get_by_text(CREDIT, exact=True)
    s.begin(5); expect(credit).to_have_count(lines)
    s.finish(right=1); page.locator("[data-questions] summary").nth(1).click()
    expect(page.locator("[data-questions] details").nth(1).get_by_text(CREDIT, exact=True)).to_have_count(lines)
    s.open("/practice"); page.get_by_role("button", name="Start 10 questions").click(); page.wait_for_selector(".q")
    expect(credit).to_have_count(lines)
    page.context.clear_cookies(); s.open("/"); page.wait_for_selector(".q .opt")
    expect(credit).to_have_count(lines)
