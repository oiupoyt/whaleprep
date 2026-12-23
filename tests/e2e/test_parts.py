"""The shared parts: the sea, its list, maths and the page frame."""
import pytest

VOYAGE = """{% extends "base.html" %}{% block head %}<link rel="stylesheet" href="/static/css/map.css">{% endblock %}
{% block main %}<div class="voyage"><section class="sea" id="sea"></section><section class="voyage-next"><h2 id="stop">Next stop</h2></section></div>{% endblock %}
{% block scripts %}<script type="module" src="/voyage.js"></script>{% endblock %}"""
SCRIPT = """import { mountSea } from '/static/js/sea.js'; import { UNITS } from '/tests/js/units.mjs';
const islands = UNITS.Chemistry.map((name, i) => ({ unit_id: i + 1, name, stage: i % 5, accuracy: 50, tries: 12 }));
window.kit = mountSea(document.querySelector('#sea'), { subject: 'Chemistry', islands, current: 3, next: 4, onPick: o => { document.querySelector('#stop').textContent = o.name; } });
document.body.dataset.ready = '1';"""
LONG = r"\(\underbrace{" + "x" * 90 + r"}_{n}\)"
MATHS = """{% extends "base.html" %}{% block main %}<div class="page"><div class="rich" id="text"><p>Find LONG now</p></div></div>{% endblock %}
{% block scripts %}<script type="module" src="/maths.js"></script>{% endblock %}""".replace("LONG", LONG)


@pytest.fixture
def voyage(site, tab):
    site.pages["/voyage"], site.files["/voyage.js"] = VOYAGE, ("text/javascript", SCRIPT)

    def go(width=390, height=844):
        page = tab("/voyage", width, height)
        page.wait_for_selector("body[data-ready]")
        return page
    return go


@pytest.fixture
def maths(site, tab):
    site.pages["/maths"] = MATHS

    def go(script, width):
        site.files["/maths.js"] = ("text/javascript", "import { renderMath } from '/static/js/math.js'; const text = document.querySelector('#text');" + script + "document.body.dataset.ready = '1';")
        page = tab("/maths", width)
        page.wait_for_selector("body[data-ready]")
        page.wait_for_timeout(150)
        return page
    return go


def sideways(page):
    return page.evaluate("document.documentElement.scrollWidth - innerWidth")


def in_view(page, unit):
    return page.evaluate("""u => { const b = document.querySelector(`.sea-stop[data-unit="${u}"]`).getBoundingClientRect(), s = document.querySelector('.sea-scroll').getBoundingClientRect(); return b.top >= s.top - 1 && b.bottom <= s.bottom + 1; }""", unit)


def test_list_pick_is_visible_on_a_phone(voyage):
    page = voyage()
    page.click("text=Show as list")
    assert page.locator(".sea-table [aria-pressed=true]").all_inner_texts() == ["Chemical Thermodynamics"]
    page.click(".sea-table >> text=Solutions")
    assert page.locator(".sea-table [aria-pressed=true]").all_inner_texts() == ["Solutions"]
    stop = page.locator("#stop")
    assert stop.inner_text() == "Solutions" and stop.bounding_box()["y"] < 844 - 52
    page.click("text=Show as map")
    assert page.locator(".sea-stop[aria-pressed=true]").get_attribute("data-unit") == "5"


def test_update_brings_the_change_into_view(voyage):
    page = voyage()
    assert not in_view(page, 15)
    page.evaluate("kit.update({ current: 15, next: 16 })")
    assert in_view(page, 15)


def test_update_without_a_move_keeps_place_and_pick(voyage):
    page = voyage()
    page.locator(".sea-stop[data-unit='5']").click()
    page.evaluate("document.querySelector('.sea-scroll').scrollTop = 40; kit.update({ subject: 'Chemistry again' })")
    assert page.evaluate("document.querySelector('.sea-scroll').scrollTop") == 40
    assert page.locator(".sea-stop[aria-pressed=true]").get_attribute("data-unit") == "5"


def test_redraw_keeps_keyboard_focus(voyage):
    page = voyage()
    focused = "document.activeElement.dataset.unit"
    page.locator(".sea-stop[data-unit='5']").focus()
    page.evaluate("kit.update({ current: 4, next: 5 })")
    assert page.evaluate(focused) == "5"
    page.set_viewport_size({"width": 820, "height": 1180})
    page.wait_for_timeout(200)
    assert page.evaluate(focused) == "5"
    page.click("text=Show as list")
    page.locator(".sea-table [data-unit='6']").focus()
    page.evaluate("kit.update({ current: 5, next: 6 })")
    assert page.evaluate(focused) == "6"


def test_long_maths_after_a_turn(maths):
    page = maths("await renderMath(text);", 1180)
    page.set_viewport_size({"width": 390, "height": 844})
    page.wait_for_timeout(200)
    assert sideways(page) <= 0


def test_long_maths_drawn_while_hidden(maths):
    page = maths("text.hidden = true; await renderMath(text); text.hidden = false;", 390)
    assert sideways(page) <= 0


def test_maths_without_its_styles_stays_as_text(maths):
    page = maths("window.go = () => renderMath(text);", 390)
    page.route("**/katex.min.css", lambda r: r.abort())
    assert page.evaluate("go()") is False
    assert page.locator(".katex").count() == 0
    page.unroute("**/katex.min.css")
    assert page.evaluate("go()") is True


def test_tab_order_matches_the_side_column(voyage):
    page = voyage(1440, 900)
    seen = []
    for _ in range(8):
        page.keyboard.press("Tab")
        seen.append(page.evaluate("document.activeElement.innerText.split(',')[0].trim()"))
    assert seen == ["Skip to content", "WhalePrep", "Voyage", "Practice", "Papers", "Mistakes", "You", "Use dark theme"]


def test_list_opens_at_the_marked_chapter(voyage):
    page = voyage()
    page.evaluate("kit.update({ current: 15, next: 16 })")
    page.click("text=Show as list")
    shown = """() => { const b = document.querySelector('.sea-table [aria-pressed=true]').getBoundingClientRect(), s = document.querySelector('.sea-list').getBoundingClientRect(); return b.top >= s.top && b.bottom <= s.bottom; }"""
    assert page.evaluate(shown)
    page.reload()
    page.wait_for_selector("body[data-ready]")
    page.evaluate("kit.update({ current: 18, next: 19 })")
    assert page.evaluate(shown)


def test_no_whale_where_the_student_has_not_been(voyage):
    page = voyage()
    page.evaluate("kit.update({ current: 900, next: 901 })")
    assert page.locator(".whale").count() == 0 and page.locator(".sea-stop").count() == 20


def test_maths_that_sets_styles_passes_the_policy(site, maths):
    """KaTeX writes a style attribute for bold symbols, frames and unknown commands. The fixture fails on any blocked style."""
    site.pages["/maths"] = MATHS.replace(LONG, r"\(\pmb{x}\) \(\fcolorbox{red}{white}{y}\) \(\nosuchcommand{z}\)")
    page = maths("await renderMath(text);", 390)
    assert page.locator(".katex").count() == 3


def test_older_tex_in_the_bank_is_drawn(site, maths):
    formulas = [r"\(\eqalign{ & a = b \cr & c = d \cr}\)", r"\(A \buildrel {(0, - 1)} \over \longrightarrow B\)", r"\(\matrix{1 & 2 \cr 3 & 4}\)", r"\(\begin{matrix} x \hfill \\ y \end{matrix}\)",
                r"\(\begin{align*} p &= q \\ r &= s \end{align*}\)", r"\(\begin{equation} E = mc^2 \end{equation}\)"]
    site.pages["/maths"] = MATHS.replace(LONG, " ".join(formulas).replace("&", "&amp;"))
    page = maths("await renderMath(text);", 390)
    assert page.locator(".katex").count() == len(formulas)
    assert page.locator(".katex-error").count() == 0
    shown = page.evaluate("[...document.querySelectorAll('.katex-html')].map(e => e.textContent).join(' ')")
    assert "\\" not in shown, shown


def test_question_openings_keep_their_powers(site, maths):
    page = maths("window.start = (await import('/static/js/question.js')).stemStart;", 390)
    for html, words in [("<p>Speed 15 ms<sup>$$-$$1</sup></p><p>Next</p>", r"Speed 15 ms\({}^{-1}\) Next"), ("10<sup>19</sup> of CO<sub>2</sub>", r"10\({}^{\text{19}}\) of CO\({}_{\text{2}}\)"), ('<img src="/static/qimg/x.webp">', "A question with a figure")]:
        assert page.evaluate("h => window.start(h)", html) == words


def test_long_maths_can_still_be_scrolled(maths):
    page = maths("await renderMath(text);", 390)
    box = page.locator(".math-long").bounding_box()
    page.mouse.move(box["x"] + 60, box["y"] + box["height"] / 2)
    page.mouse.wheel(120, 0)
    page.wait_for_timeout(400)
    assert page.evaluate("document.querySelector('.math-long').scrollLeft") > 0
