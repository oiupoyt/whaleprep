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


# ---- Size, theme and what a screen reader hears ----

def show(people, monkeypatch, width, stem=PLAIN[0], options=PLAIN, **sizes):
    """Opens an exam whose figures are plain drawings of the given widths."""
    for module in ("mock_learn", "mock_papers"):
        monkeypatch.setattr(f"{module}.STEMS", [stem] * 3)
        monkeypatch.setattr(f"{module}.OPTIONS", options)
    s = people(width=width)

    def draw(route):
        w = sizes[route.request.url.split("/")[-1].split(".")[0]]
        route.fulfill(content_type="image/svg+xml", body=f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="200"><rect width="{w}" height="200" fill="white"/><path d="M0 0L{w} 200" stroke="black"/></svg>')
    s.page.route("**/static/qimg/nta/**", draw)
    s.begin(5)
    s.page.wait_for_timeout(400)
    return s.page


def picture(name): return f'<img src="/static/qimg/nta/{name}.webp" alt="Figure">'
def boxes(page, where): return page.evaluate("w => [...document.querySelectorAll(w + ' .figure')].map(f => ({ box: f.clientWidth, all: f.scrollWidth, picture: Math.round(f.querySelector('img').getBoundingClientRect().width) }))", where)
def sideways(page): return page.evaluate("document.documentElement.scrollWidth - innerWidth")


def test_wide_figures_stay_readable_on_a_phone(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<p>See {picture('wide')} and {picture('small')}</p>", [picture("wide"), picture("small"), "three", "four"], wide=900, small=400)
    wide, small = boxes(page, ".q-stem")
    assert wide["picture"] >= 630 and wide["all"] > wide["box"] and small["all"] == small["box"] and small["picture"] > 320
    option, _ = boxes(page, ".opts")
    assert option["picture"] >= 630 and option["all"] > option["box"] > 300
    assert sideways(page) <= 0
    expect(page.get_by_text("Slide the figure sideways to see all of it.")).to_have_count(1)
    expect(page.get_by_text("Slide a picture sideways to see all of it.")).to_be_visible()
    page.set_viewport_size({"width": 1440, "height": 900}); page.wait_for_timeout(300)
    assert all(f["all"] == f["box"] for f in boxes(page, ".q"))
    expect(page.get_by_text("Slide the figure sideways to see all of it.").first).to_be_hidden()


def test_figures_that_fit_have_no_hint(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<p>{picture('a')}</p>", [picture("a")] * 4, a=220)
    assert {f["picture"] for f in boxes(page, ".q")} == {220}
    assert not page.get_by_text("sideways to see all of it").first.is_visible()


def test_wide_picture_options_get_a_row_each_on_a_monitor(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 1440, options=[picture("wide")] * 4, wide=600)
    assert len({round(o.bounding_box()["x"]) for o in page.locator(".opt").all()}) == 1
    assert {f["picture"] for f in boxes(page, ".opts")} == {600}


def test_small_picture_options_stay_in_two_columns(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 1440, options=[picture("a")] * 4, a=200)
    assert len({round(o.bounding_box()["x"]) for o in page.locator(".opt").all()}) == 2


def test_figures_sit_on_white_in_the_dark(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<p>{picture('a')}</p>", [picture("a")] * 4, a=200)
    page.emulate_media(color_scheme="dark")
    assert page.locator(".figure").count() == 5
    for f in page.evaluate("[...document.querySelectorAll('.figure')].map(f => { const s = getComputedStyle(f), a = f.getBoundingClientRect(), b = f.querySelector('img').getBoundingClientRect(); return [s.backgroundColor, Math.round(b.left - a.left), Math.round(a.right - b.right), Math.round(b.top - a.top), Math.round(a.bottom - b.bottom)]; })"):
        assert f[0] == "rgb(255, 255, 255)" and min(f[1:]) >= 6 and len(set(f[1:])) == 1, f


def test_picture_options_say_so(people, monkeypatch):  # noqa: F811
    from test_spoken import options as names, read_out, text, tree
    page = show(people, monkeypatch, 390, f"<p>Which one? {picture('a')}</p>", [picture("a")] * 4, a=200)
    assert names(page) == ["A, picture", "B, picture", "C, picture", "D, picture"]
    assert read_out(page).count("The options are pictures. They have no description.") == 1
    assert [text(n) for n in tree(page) if n["role"]["value"] == "image" and "igure" in text(n)] == ["Figure, no description"]
    group = next(n for n in tree(page) if n["role"]["value"] == "group" and "Question 1" in text(n))
    assert group["description"]["value"] == "The options are pictures. They have no description."


def test_some_picture_options_are_named(people, monkeypatch):  # noqa: F811
    from test_spoken import options as names, read_out
    page = show(people, monkeypatch, 390, "<p>Which one?</p>", [picture("a"), "two", picture("a"), "four"], a=200)
    assert names(page) == ["A, picture", "B, two", "C, picture", "D, four"]
    assert "Options A and C are pictures. They have no description." in read_out(page)


def test_arrow_keys_slide_a_figure_without_leaving_the_question(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<p>{picture('wide')}</p>", wide=900)
    figure = page.get_by_role("group", name="Figure, slides sideways")
    figure.focus(); page.keyboard.press("ArrowRight"); page.wait_for_timeout(500)
    assert figure.evaluate("f => f.scrollLeft") > 0 and page.locator("[data-at]").inner_text() == "Question 1 of 5"


def test_figures_in_a_table_keep_their_size(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<table><tr><td>List I</td><td>List II</td></tr><tr><td>{picture('a')}</td><td>{picture('a')}</td></tr></table>", a=300)
    assert {f["picture"] for f in boxes(page, ".q-stem")} == {300} and sideways(page) <= 0
    expect(page.get_by_text("Slide the table sideways to see all of it.")).to_be_visible()
    table = page.locator(".q-stem table")
    table.focus(); page.keyboard.press("ArrowRight"); page.wait_for_timeout(500)
    assert table.evaluate("t => t.scrollLeft") > 0 and page.locator("[data-at]").inner_text() == "Question 1 of 5"
    page.set_viewport_size({"width": 1440, "height": 900}); page.wait_for_timeout(300)
    assert page.get_by_text("Slide the table sideways").count() == 0


def test_a_figure_that_nearly_fits_shrinks_instead_of_hiding_its_edge(people, monkeypatch):  # noqa: F811
    page = show(people, monkeypatch, 390, f"<p>{picture('circuit')}</p>", circuit=515)
    figure, = boxes(page, ".q-stem")
    assert figure["all"] == figure["box"] and 0.6 * 515 < figure["picture"] < 0.7 * 515
    assert page.get_by_text("Slide the figure").count() == 0
