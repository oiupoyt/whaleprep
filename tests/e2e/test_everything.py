"""Visits every page on the real server at four widths in both themes. Needs WHALEPREP_BIN.

With WHALEPREP_REAL_BANK=path/to/bank.db it uses the whole question bank, otherwise the fixture.
"""
import os
import sqlite3
from contextlib import closing
from pathlib import Path
from urllib.parse import quote

import pytest
from playwright.sync_api import expect
from real import BINARY, RealSite

pytestmark = pytest.mark.skipif(not BINARY, reason="needs the real server: set WHALEPREP_BIN")
CHECKS = (Path(__file__).parent / "checks.js").read_text().split("\n", 1)[1]  # past its opening comment
OPTION_LETTERS = {letter + mark for letter in "ABCD" for mark in ("", ",", " ,")}
WIDTHS, THEMES = [390, 820, 1024, 1440], ["light", "dark"]


class Site(RealSite):
    real_bank = "WHALEPREP_REAL_BANK" in os.environ

    def __init__(self):
        super().__init__()
        with closing(sqlite3.connect(f"file:{quote(str(self.bank_file))}?mode=ro", uri=True)) as bank:
            self.widest, = bank.execute("SELECT id FROM units WHERE name='Chemical Thermodynamics' AND exam='main'").fetchone()


@pytest.fixture(scope="module")
def site():
    s = Site()
    yield s
    s.close()


class Visitor:
    def __init__(self, site, browser, width, theme="light", name=None):
        self.site, self.problems = site, []
        self.context = browser.new_context(viewport={"width": width, "height": 900 if width > 900 else 844}, color_scheme=theme)
        self.context.set_default_timeout(15_000)
        self.page = self.context.new_page()
        self.page.on("pageerror", lambda e: self.problems.append(f"{self.at}: script error {e}"))
        self.page.on("console", lambda m: m.type == "error" and self.expected not in m.text and self.problems.append(f"{self.at}: {m.text} {m.location.get('url', '')}"))
        self.at, self.expected, self.links = "", "\0", set()
        if name:
            self.send("/test-login", data={"name": name})

    def send(self, path, **body):
        r = self.context.request.post(self.site.origin + path, headers={"origin": self.site.origin}, max_redirects=0, **body)
        assert r.status < 400, f"{path}: {r.status} {r.text()[:200]}"
        return r

    def go(self, path, ready="h1"):
        self.at = path
        self.page.goto(self.site.origin + path)
        self.page.wait_for_selector(ready)

    def check(self, what):
        self.at = what
        self.page.wait_for_timeout(250)
        self.problems += [f"{what}: {p}" for p in self.page.evaluate(CHECKS)]
        self.problems += [f"{what}: {p}" for p in self.unnamed()]
        self.links |= set(self.page.evaluate("[...document.querySelectorAll('a[href]')].filter(a => !a.getAttribute('href').startsWith('#')).map(a => a.href.split('#')[0])"))

    def unnamed(self):
        """What a screen reader would call each control, from the browser's own accessibility tree."""
        tool = self.context.new_cdp_session(self.page)
        nodes = tool.send("Accessibility.getFullAXTree")["nodes"]
        tool.detach()
        roles = {"button", "link", "textbox", "spinbutton", "checkbox", "radio", "combobox", "searchbox", "switch", "dialog"}
        named = lambda n: n.get("name", {}).get("value", "").strip()
        bare = [f"option {named(n)} says nothing but its letter" for n in nodes if not n["ignored"] and n["role"]["value"] == "button" and named(n) in OPTION_LETTERS]
        return bare + [f"a {n['role']['value']} has no name" for n in nodes if not n["ignored"] and n["role"]["value"] in roles and not n.get("name", {}).get("value", "").strip()]

    # Reaching the states that have no address of their own
    def session(self, unit=1, **form): return self.send("/practice", form=form or {"unit": str(unit)}).headers["location"]
    def build(self, count=10, minutes=20, **want):
        r = self.context.request.post(self.site.origin + "/api/papers", headers={"origin": self.site.origin}, data={"count": count, "minutes": minutes, **want})
        assert r.ok, r.text()
        return r.json()
    def exam(self, **want): return self.send(self.build(**want)["start_url"]).headers["location"]
    def answer(self):
        """Gives some answer to the open practice question."""
        box = self.page.locator(".q-number input")
        if box.count():
            box.fill("123456")
            self.page.click("[data-check]")
        else:
            self.page.locator(".opt").first.click()
        self.page.wait_for_selector("[data-feedback]")
        self.page.wait_for_timeout(150)
    def finish_exam(self, path):
        self.go(path, ".q")
        for _ in range(4):
            if self.page.locator(".opt").count(): self.page.locator(".opt").first.click()
            self.page.locator("[data-do=next]").click()
        expect(self.page.locator("[data-status]")).to_have_text("Saved")
        attempt = path.split("/")[-1]
        self.send(f"/api/attempts/{attempt}/submit", data={"items": []})
        return f"/result/{attempt}"


def welcome(v):
    """Picks the chapter whose name is hardest to fit, so that it is the next stop on the home page."""
    v.send("/welcome", form={"unit": str(v.site.widest)})


@pytest.mark.parametrize("theme", THEMES)
@pytest.mark.parametrize("width", WIDTHS)
def test_visitor_pages(site, browser, width, theme):
    owner = Visitor(site, browser, 1440, name="Owner")
    share = owner.build()["share_url"]
    v = Visitor(site, browser, width, theme)
    v.go("/", ".opt"); v.check("front page")
    v.page.locator(".opt").first.click(); v.page.wait_for_selector("[data-feedback]"); v.check("front page, sample answered")
    for path in ("/sign-in", "/privacy", "/terms", share): v.go(path); v.check(path)
    v.expected = "404"
    v.go("/no-such-page"); v.check("missing page")
    v.expected = "\0"
    follow(v)
    report(v)


@pytest.mark.parametrize("theme", THEMES)
@pytest.mark.parametrize("width", WIDTHS)
def test_student_pages(site, browser, width, theme):
    v = Visitor(site, browser, width, theme, name=f"Student {width} {theme}")
    page = v.page
    v.go("/", "#welcome"); v.check("first visit")
    v.expected = "422"
    page.click("text=Continue"); page.wait_for_selector("[role=alert]"); v.check("first visit, nothing picked")
    v.expected = "\0"
    welcome(v)
    v.go("/mistakes"); v.check("mistakes, none yet")
    v.go("/papers"); v.check("papers, none taken")

    v.go("/", "#sea[data-settled]"); v.check("home")
    for subject in ("Chemistry", "Maths"): page.get_by_role("button", name=subject, exact=True).click(); v.check(f"home, {subject}")
    page.click("text=Show as list"); v.check("home as a list"); page.click("text=Show as map")

    session = v.session()
    v.go(session, ".q"); v.check("practice")
    for n in range(10):
        v.answer()
        if n < 4: v.check(f"practice, question {n + 1} answered")
        page.locator("[data-do=next]").click()
    page.wait_for_selector("[data-summary]"); v.check("practice, finished")
    v.go("/", "#sea[data-settled]"); v.check("home after a session")
    v.go("/practice"); v.check("practice page")
    site.db.execute("UPDATE retries SET due_day=0")
    v.go("/mistakes"); v.check("mistakes due")

    v.go("/papers/new", "[data-match]:not(:empty)"); v.check("making a paper")
    page.fill("#count", "4"); page.click("text=Make this paper"); v.check("making a paper, wrong number")
    page.fill("#count", "5"); page.click("text=Make this paper"); page.wait_for_selector("[data-ready]"); v.check("paper ready")

    path = v.exam()
    v.go(path, ".q"); v.check("exam")
    if page.locator("[data-do=map]").is_visible():
        page.click("[data-do=map]"); v.check("exam, all questions"); page.click("[data-do=close-map]")
    page.locator(".exam-map .pal button").last.dispatch_event("click"); v.check("exam, last question")
    page.click("[data-do=next]"); page.wait_for_selector("#submit-dialog[open]"); v.check("exam, submitting")
    page.click("[data-do=stay]")
    for key in ("mark", "back"): page.locator(f"[data-do={key}]").click()
    page.locator(".opt").first.click() if page.locator(".opt").count() else page.locator(".q-number input").fill("7")
    page.locator("[data-do=mark]").click()
    if page.locator("[data-do=map]").is_visible(): page.click("[data-do=map]")
    v.check("exam, marked questions")
    result = v.finish_exam(path)
    v.go(result, "[data-questions] details"); v.check("result")
    for i in range(4): page.locator("[data-questions] summary").nth(i).click()
    v.check("result, questions open")
    page.click("text=Marks by chapter"); v.check("result, chapters")
    still_open = v.exam()
    v.go("/papers"); page.locator(".paper summary").first.click(); v.check("papers"); page.keyboard.press("Tab")
    v.go("/you"); v.check("you")
    page.click("text=Delete my account"); v.check("you, deleting"); page.click("text=Continue"); v.check("you, deleting, last step")
    follow(v)
    assert still_open
    report(v)


def report(v): assert not v.problems, "\n" + "\n".join(dict.fromkeys(v.problems))


def follow(v):
    """Every link leads to a page."""
    v.at = "links"
    for link in sorted(v.links):
        if not link.startswith(v.site.origin): continue
        r = v.context.request.get(link)
        if r.status != 200: v.problems.append(f"link {link} gives {r.status}")


# ---- The limit on changes ----

def use_up_the_minute(v):
    for _ in range(400):
        r = v.context.request.post(v.site.origin + "/api/papers/count", headers={"origin": v.site.origin}, data={})
        if r.status == 429: return r.json()["error"]
    raise AssertionError("400 changes in a row and no limit")


@pytest.mark.parametrize("width", [390, 1440])
def test_limit_page_can_be_read(site, browser, width):
    v = Visitor(site, browser, width, name=f"Busy {width}")
    welcome(v)
    v.go("/practice")
    site.post("/test-clock", {"advance": 0})  # stops the clock, so the allowance does not refill by itself
    said = use_up_the_minute(v)
    v.expected = "429"
    v.page.get_by_role("button", name="Start 10 questions").click()
    expect(v.page.get_by_text(said)).to_be_visible()
    v.check("too many changes")
    v.page.get_by_role("link", name="Go to the home page").click()
    v.page.wait_for_selector("#sea[data-settled]")
    site.post("/test-clock", {"set": 0})
    report(v)


def test_exam_keeps_answers_through_the_limit(site, browser):
    v = Visitor(site, browser, 390, name="Busy in an exam")
    welcome(v)
    path, status = v.exam(), v.page.locator("[data-status]")
    v.expected = "429"
    v.go(path, ".q")
    site.post("/test-clock", {"advance": 0})  # stops the clock, so the allowance does not refill by itself
    use_up_the_minute(v)
    if v.page.locator(".opt").count(): v.page.locator(".opt").first.click()
    else: v.page.locator(".q-number input").fill("7")
    expect(status).to_have_text("Kept on this device")
    v.page.wait_for_timeout(1500)
    expect(status).not_to_have_text("Saved")
    site.post("/test-clock", {"advance": 60_000})
    expect(status).to_have_text("Saved", timeout=20_000)
    site.post("/test-clock", {"set": 0})
    assert site.one("SELECT count(*) FROM answers WHERE attempt_id=? AND value<>''", path.split("/")[-1]) == 1
    report(v)


# ---- Controls ----

NOTE = """() => { window.happened = []; window.typed = () => [...document.querySelectorAll('input')].map(e => e.value).join('|'); window.before = window.typed(); const add = x => window.happened.push(x);
  new MutationObserver(m => add('page ' + m.length)).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  for (const t of ['submit', 'scroll', 'toggle', 'change', 'close']) addEventListener(t, () => add(t), true); }"""
PICK = """() => { const found = new Map(), modal = document.querySelector('dialog[open], [aria-modal="true"]');
  for (const e of document.querySelectorAll('button, summary, a[href], input:not([type=hidden]), select')) {
    if (modal && !modal.contains(e)) continue;
    if (!e.checkVisibility() || e.disabled || e.getAttribute('aria-disabled') === 'true' || e.closest('[inert]')) continue;
    // Already chosen, so pressing it again rightly does nothing.
    if (e.getAttribute('aria-pressed') === 'true' || e.getAttribute('aria-current') || (e.type === 'radio' && e.checked)) continue;
    if (/^(Sign out|Skip to content)$/.test(e.textContent.trim())) continue;
    const kind = [e.tagName, e.type, e.className, e.parentElement.className, e.dataset.do].join('|');
    found.set(kind, [...(found.get(kind) || []), e]);
  }
  // Rows of the same control are one kind; try its first and last.
  return [...found.values()].flatMap(l => [...new Set([l[0], l.at(-1)])]).map((e, i) => { e.setAttribute('data-try', i); return (e.getAttribute('aria-label') || e.labels?.[0]?.innerText || e.textContent).trim().slice(0, 50) || e.tagName; }); }"""


@pytest.mark.parametrize("width", [390, 1440])
def test_every_control_does_something(site, browser, width):
    v = Visitor(site, browser, width, name=f"Clicker {width}")
    welcome(v)
    page, dead, tried = v.page, [], 0
    result = v.finish_exam(v.exam())
    session, exam, share = v.session(), v.exam(), v.build()["share_url"]
    pages = [("/", "#sea[data-settled]"), ("/practice", "h1"), (session, ".q"), ("/mistakes", "h1"), ("/papers", "h1"), ("/papers/new", "[data-match]:not(:empty)"), (exam, ".q"), (result, "[data-questions] details"), ("/you", "h1"), (share, "h1"), ("/privacy", "h1")]
    for path, ready in pages:
        v.go(path, ready); page.wait_for_timeout(200)
        for i, name in enumerate(page.evaluate(PICK)):
            v.go(path, ready); page.wait_for_timeout(120)
            if page.evaluate(PICK)[i:i + 1] != [name]: continue  # the page moved on, such as a question now answered
            page.evaluate(NOTE)
            before, asked = page.url, []
            listen = lambda r: asked.append(r.url)
            page.on("request", listen)
            control = page.locator(f"[data-try='{i}']")
            kind = control.evaluate("e => e.type")
            # A box to type in or a list has to be used, not only clicked.
            if kind == "select-one": control.select_option(index=0); control.press("Tab")
            elif kind in ("number", "text") and control.is_editable(): control.fill("7"); control.press("Tab")
            else: control.click()
            page.wait_for_timeout(250)
            page.remove_listener("request", listen)
            tried += 1
            if not (asked or page.url != before or page.evaluate("(window.happened || ['left']).length || window.typed() !== window.before")): dead.append(f"{path}: {name}")
    print(f"{tried} controls tried at {width} px")
    assert not dead, "\n".join(dead)
    assert tried > 60
    report(v)


@pytest.mark.parametrize("width", [390, 1440])
def test_every_control_is_reached_by_keyboard(site, browser, width):
    v = Visitor(site, browser, width, name=f"Keys {width}")
    welcome(v)
    page, missed = v.page, []
    result = v.finish_exam(v.exam())
    pages = [("/", "#sea[data-settled]"), ("/practice", "h1"), (v.session(), ".q"), ("/papers", "h1"), ("/papers/new", "[data-match]:not(:empty)"), (v.exam(), ".q"), (result, "[data-questions] details"), ("/you", "h1")]
    for path, ready in pages:
        v.go(path, ready); page.wait_for_timeout(250)
        total = page.evaluate("""() => { let n = 0; const groups = new Set(); for (const e of document.querySelectorAll('button, summary, a[href], input:not([type=hidden]), select')) {
            if (!e.checkVisibility() || e.disabled) continue;
            if (e.type === 'radio') { if (groups.has(e.name)) continue; groups.add(e.name); }  // arrow keys move inside a group
            e.dataset.want = ++n; } document.activeElement.blur(); scrollTo(0, 0); return n; }""")
        for _ in range(total + 6):
            page.keyboard.press("Tab")
            page.evaluate("""() => { const e = document.activeElement; if (e === document.body) return; const s = getComputedStyle(e), box = getComputedStyle(e.closest('.opt') || e);
              (e.type === 'radio' ? document.querySelector(`[name="${e.name}"][data-want]`) : e).dataset.got = [s, box].some(x => x.outlineStyle !== 'none' && parseFloat(x.outlineWidth) > 0) ? 'ring' : 'no ring'; }""")
        missed += [f"{path}: {x}" for x in page.evaluate("[...document.querySelectorAll('[data-want]')].filter(e => e.dataset.got !== 'ring').map(e => `${(e.getAttribute('aria-label') || e.textContent || e.name).trim().slice(0, 40)} (${e.dataset.got || 'not reached'})`)")]
    assert missed == [] and v.problems == []


def test_a_sideways_scroll_names_the_question(site, browser):
    """The check itself: it must find the culprit and its question, also inside the exam's own scrolling box."""
    v = Visitor(site, browser, 1024, name="Wide")
    welcome(v)
    v.go(v.exam(), ".q .q-stem")
    number = v.page.evaluate("document.querySelector('.q-name').id.match(/\\d+$/)[0]")
    v.page.evaluate("document.querySelector('.q-stem').append(Object.assign(document.createElement('p'), { textContent: 'far too wide', className: 'far' })); document.querySelector('.far').style.width = '3000px'")
    found = [p for p in v.page.evaluate(CHECKS) if "sideways" in p]
    assert len(found) == 1 and "far too wide" in found[0] and found[0].endswith(f"in question {number}"), found
