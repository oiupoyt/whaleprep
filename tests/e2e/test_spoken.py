"""What a screen reader gets for maths, from Chromium's own accessibility tree."""
import pytest
from playwright.sync_api import expect
from real import BINARY
from test_papers import people  # noqa: F401

pytestmark = pytest.mark.skipif(bool(BINARY), reason="sets its own question text")
OPTIONS = [r"\(\frac{a}{b}\)", r"\(\sqrt{2}\)", r"O$$_2$$gas", r"about \(3 \times 10^8\) m<sup>2</sup>"]
NAMES = ["A, a over b", "B, square root of 2", "C, O sub 2 gas", "D, about 3 times 10 to the power 8 m superscript 2"]


def tree(page):
    tool = page.context.new_cdp_session(page)
    nodes = [n for n in tool.send("Accessibility.getFullAXTree")["nodes"] if not n["ignored"]]
    tool.detach()
    return nodes


def text(node): return " ".join(node.get("name", {}).get("value", "").split())
def options(page): return [text(n) for n in tree(page) if n["role"]["value"] == "button" and text(n)[:2] in ("A,", "B,", "C,", "D,")]
def read_out(page): return " ".join(text(n) for n in tree(page) if n["role"]["value"] == "StaticText")


def test_every_option_and_question_says_its_maths(people, monkeypatch):  # noqa: F811
    for module in ("mock_learn", "mock_papers"):
        monkeypatch.setattr(f"{module}.STEMS", [r"<p>Find \(\vec{F}\) once</p>"] * 3)
        monkeypatch.setattr(f"{module}.OPTIONS", OPTIONS)
        monkeypatch.setattr(f"{module}.SOLUTION", r"<p>Since \(\alpha = \beta\) here</p>")
    s = people(width=1440)
    page = s.page

    def check(where, names=NAMES):
        expect(page.locator(".q .katex").nth(4)).to_be_attached()
        page.wait_for_timeout(200)
        assert options(page) == names, where
        said = read_out(page)
        assert said.count("vector F") == 1 and said.count("square root of 2") == 1, (where, said)
        assert "\\" not in said and page.locator(".q math").count() == 0, where
        return said

    s.begin(5); check("exam")
    marked = [NAMES[0], NAMES[1] + " Correct", *NAMES[2:]]
    s.finish(right=1); page.locator("[data-questions] summary").first.click()
    marked[1] = "B, square root of 2 Correct"
    assert check("result", marked).count("alpha equals beta") == 1
    s.start(); check("practice")
    s.pick(); assert check("practice, answered", marked).count("alpha equals beta") == 1
    page.context.clear_cookies(); s.open("/"); page.wait_for_selector(".q .opt"); check("front page")


def test_an_option_that_is_a_table_says_its_cells(people, monkeypatch):  # noqa: F811
    table = r"<table><thead><tr><th>System A</th><th>System B</th></tr></thead><tbody><tr><td>Falls</td><td>\(x^2\)</td></tr></tbody></table>"
    for module in ("mock_learn", "mock_papers"): monkeypatch.setattr(f"{module}.OPTIONS", [table, "two", "three", "four"])
    s = people(width=390)
    s.start(); s.page.wait_for_selector(".opt .katex"); s.page.wait_for_timeout(200)
    assert options(s.page)[0] == "A, System A, System B; Falls, x squared"
