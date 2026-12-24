"""The exam screen. The first twelve tests are the plan's. With WHALEPREP_BIN set they run on the real server."""
import pytest
from playwright.sync_api import expect
from real import BINARY


def test_reload_keeps_clock(exam): exam.wait(3); before = exam.seconds_left(); exam.page.reload(); assert exam.seconds_left() <= before
def test_slow_link_keeps_last_choice(exam): exam.slow(800); exam.pick("A"); exam.pick("C"); exam.expect_status("Saved"); assert exam.stored() == "C"
def test_rejected_save_is_honest(exam): exam.fail_saves(429); exam.pick("B"); exam.expect_status("Kept on this device")
def test_saves_again_once_the_limit_lifts(exam):
    exam.fail_saves(429); exam.pick("B"); exam.expect_status("Kept on this device")
    exam.page.unroute("**/api/**"); exam.expect_status("Saved"); assert exam.stored() == "B"
def test_offline_then_back(exam):
    exam.offline(True); [exam.answer_and_next("A") for _ in range(5)]; exam.offline(False); exam.expect_status("Saved"); assert exam.stored_count() == 5
def test_time_up_submits_without_asking(exam): exam.jump_to_deadline(); exam.page.wait_for_url("**/result/**"); assert exam.dialogs == []
def test_wake_after_deadline(exam): exam.sleep_past_deadline(); exam.page.wait_for_url("**/result/**")
def test_expired_session_keeps_answers(exam): exam.drop_session(); exam.pick("D"); exam.expect_status("Sign in again"); exam.sign_in_again(); exam.expect_status("Saved"); assert exam.stored() == "D"
def test_two_tabs(exam): other = exam.second_tab(); exam.pick("A"); other.pick("C"); assert exam.stored() == "C"
def test_missing_figure(exam): exam.break_figures(); exam.open_question_with_figure(); exam.expect_text("Figure did not load")
def test_keyboard(exam): exam.press("3"); exam.press("ArrowRight"); assert exam.question_number() == 2 and exam.stored(1) == "C"
def test_mark_and_next(exam): exam.click("Mark for review"); assert exam.palette(1) == "marked"
def test_no_sideways_scroll(exam, width): assert exam.page.evaluate("document.documentElement.scrollWidth <= innerWidth")


def sideways(page): return page.evaluate("document.documentElement.scrollWidth - innerWidth")


def test_every_question_fits(exam, width):
    for n in [2, 3, 4, 5, 21, 25, 75]:
        exam.go(n)
        exam.page.wait_for_timeout(60)
        assert sideways(exam.page) <= 0, n
    assert exam.page.evaluate("Math.min(...[...document.querySelectorAll('.exam-buttons .btn')].map(b => b.offsetHeight).filter(Boolean))") >= 44


def test_options_are_big_targets(exam, width):
    assert min(b["height"] for b in [o.bounding_box() for o in exam.page.locator(".opt").all()]) >= 48


def test_both_tabs_show_the_later_answer(exam):
    other = exam.second_tab()
    exam.pick("A")
    expect(other.page.locator(".opt[data-value=A]")).to_have_attribute("aria-pressed", "true")
    other.pick("C")
    expect(exam.page.locator(".opt[data-value=C]")).to_have_attribute("aria-pressed", "true")
    assert exam.stored() == "C"


def test_newer_answer_from_another_device_is_shown(exam):
    exam.server.put(1, "D", exam.server.now() + 3_600_000)
    exam.pick("A")
    expect(exam.page.locator(".opt[data-value=D]")).to_have_attribute("aria-pressed", "true")
    exam.expect_status("Saved")
    exam.pick("B")
    assert exam.stored() == "B"


def test_answers_survive_closing_the_page_offline(exam):
    exam.fail_saves(500)
    exam.pick("B")
    exam.expect_status("Kept on this device")
    exam.tabs.remove(exam.page)
    exam.page.close()
    exam.page = exam.new_page()
    expect(exam.page.locator(".opt[data-value=B]")).to_have_attribute("aria-pressed", "true")
    assert exam.stored() == "B"


def test_figure_can_be_loaded_again(exam):
    exam.break_figures()
    exam.open_question_with_figure()
    exam.expect_text("Figure did not load")
    exam.mend_figures()
    exam.click("Try again")
    expect(exam.page.locator(".figure-gone")).to_have_count(0)
    assert exam.page.evaluate("[...document.querySelectorAll('.q img')].every(i => !i.hidden)")


def test_reload_returns_to_the_same_question(exam):
    exam.go(30)
    exam.page.reload()
    exam.page.wait_for_selector(".q")
    assert exam.question_number() == 30


def test_number_answers(exam):
    exam.go(21)
    box = exam.page.locator(".q-number input")
    assert box.get_attribute("inputmode") == "decimal"
    box.type("-")
    exam.expect_text("Not a number yet")
    box.type("3,5")
    assert exam.stored(21) == "-3.5"
    exam.click("Change sign")
    exam.expect_status("Saved")
    exam.wait(0.6)
    assert exam.stored(21) == "3.5"
    exam.click("Clear answer")
    exam.wait(0.6)
    assert exam.stored(21) == "" and box.input_value() == ""


def test_typing_a_number_goes_to_the_box(exam):
    exam.go(21)
    exam.press("4"); exam.press("2")
    assert exam.stored(21) == "42"


def test_a_sixth_number_is_stopped_with_a_reason(exam):
    exam.server.limit_numbers(2)
    exam.page.reload()
    exam.page.wait_for_selector(".q")
    for n in (21, 22):
        exam.go(n)
        exam.page.locator(".q-number input").fill("7")
    exam.go(23)
    exam.expect_text("You have answered 2 of these in Physics. Clear one first.")
    assert not exam.page.locator(".q-number input").is_editable()
    exam.go(46)
    assert exam.page.locator(".q-number input").is_editable()


def test_unscored_question_says_so(exam):
    exam.go(25)
    exam.expect_text("Not marked")


def test_submit_lists_what_is_left(exam, width):
    exam.pick("A")
    exam.click("Mark for review")
    if width < 1440: exam.click("All questions")
    exam.click("Submit paper")
    exam.expect_text("74 not answered")
    exam.expect_text("1 marked for review")
    exam.page.get_by_role("button", name="Go to question 7", exact=True).click()
    assert exam.question_number() == 7
    if width < 1440: exam.click("All questions")
    exam.click("Submit paper")
    exam.page.locator("#submit-dialog [data-do=send]").click()
    exam.page.wait_for_url("**/result/**")
    assert exam.server.value(1) == "A" and exam.dialogs == []


def test_submit_offline_keeps_the_paper_open(exam):
    exam.pick("A")
    exam.expect_status("Saved")
    exam.offline(True)
    exam.click("Submit paper")
    send = exam.page.locator("#submit-dialog [data-do=send]")
    send.click()
    exam.expect_text("Could not reach WhalePrep")
    exam.offline(False)
    send.click()
    exam.page.wait_for_url("**/result/**")


def test_last_answer_before_the_deadline_is_sent(exam):
    exam.pick("B")
    exam.jump_to_deadline()
    exam.page.wait_for_url("**/result/**")
    assert exam.server.value(1) == "B"


def test_changed_device_clock_does_not_end_the_paper(exam):
    exam.page.evaluate("const real = Date.now; Date.now = () => real() + 4 * 3600e3")
    exam.wait(1.5)
    assert "/exam/" in exam.page.url and exam.seconds_left() > 10_000
    assert not exam.server.submitted


def test_going_back_after_the_end_does_not_reopen_it(exam):
    exam.jump_to_deadline()
    exam.page.wait_for_url("**/result/**")
    exam.page.goto(f"{exam.server.origin}/exam/{exam.server.attempt}")
    assert "/result/" in exam.page.url


def test_map_on_a_phone_closes_with_escape(browser, exam):
    exam.page.set_viewport_size({"width": 390, "height": 844})
    exam.click("All questions")
    expect(exam.page.get_by_role("dialog", name="All questions")).to_be_visible()
    exam.press("Escape")
    expect(exam.page.locator("#exam-map")).to_be_hidden()
    assert exam.page.evaluate("document.activeElement.dataset.do") == "map"


def test_palette_groups(exam):
    assert exam.page.locator(".exam-groups h3").all_inner_texts() == ["Physics", "Chemistry", "Maths"]


def test_submit_buttons_stay_in_view(exam, width):
    if width < 1440: exam.click("All questions")
    exam.click("Submit paper")
    box = exam.page.locator("#submit-dialog [data-do=send]").bounding_box()
    assert box["y"] + box["height"] <= exam.page.viewport_size["height"]


def almost_over(exam):
    exam.server.advance(exam.server.deadline - exam.server.now() - 2500)
    exam.wake()
    exam.wait(0.5)


def test_time_up_offline_waits_for_the_connection(exam):
    almost_over(exam)
    exam.offline(True)
    exam.pick("C")
    expect(exam.page.get_by_role("dialog", name="Time is up")).to_be_visible(timeout=6000)
    exam.expect_text("Could not reach WhalePrep")
    exam.press("Escape")
    expect(exam.page.get_by_role("dialog", name="Time is up")).to_be_visible()
    exam.offline(False)
    exam.page.wait_for_url("**/result/**")
    assert exam.server.value(1) == "C"


def test_time_up_signed_out_offers_sign_in(exam):
    almost_over(exam)
    exam.drop_session()
    expect(exam.page.get_by_role("dialog", name="Time is up").get_by_role("link", name="Sign in again")).to_be_visible(timeout=8000)
    exam.sign_in_again()
    exam.page.wait_for_url("**/result/**")


def test_answers_that_came_too_late_are_counted_for_the_result_page(exam):
    exam.offline(True)
    exam.pick("A")
    exam.server.advance(exam.server.deadline - exam.server.now() + 60_000)
    exam.offline(False)
    exam.page.wait_for_url("**/result/**")
    if BINARY:
        exam.expect_text("1 answer did not reach us in time, so it does not count.")
    else:
        assert exam.page.evaluate("JSON.parse(sessionStorage.getItem('wp-exam-late'))") == {"attempt": exam.server.attempt, "late": 1}


def test_time_is_spoken_once(exam):
    exam.server.advance(exam.server.deadline - exam.server.now() - 5 * 60_000 - 1500)
    exam.wake()
    expect(exam.page.locator("[data-say]")).to_have_text("5 minutes left", timeout=5000)


def test_phone_buttons_take_two_rows(exam):
    exam.page.set_viewport_size({"width": 390, "height": 844})
    assert exam.page.locator(".exam-buttons").bounding_box()["height"] <= 140
    exam.pick("A")
    exam.click("Clear answer")
    exam.expect_status("Saved")
    exam.wait(0.6)
    assert exam.stored() == ""


def test_unscored_numbers_do_not_use_up_the_five(exam):
    exam.server.limit_numbers(2)
    exam.page.reload()
    exam.page.wait_for_selector(".q")
    box = exam.page.locator(".q-number input")
    for n in (25, 21):  # question 25 is not scored
        exam.go(n)
        box.fill("7")
    exam.go(22)
    assert box.is_editable()
    box.fill("7")
    exam.go(23)
    assert not box.is_editable()
    exam.go(25)
    box.fill("8")
    exam.go(22); exam.go(25)
    assert box.is_editable() and exam.stored(25) == "8"


def test_options_are_lettered_and_take_both_keys(exam):
    assert exam.page.locator(".opt > i").all_inner_texts() == ["A", "B", "C", "D"]
    exam.expect_text("Keyboard: A to D picks an answer, arrow keys move.")
    for key, want in [("b", "B"), ("D", "D"), ("1", "A")]:
        exam.press(key)
        expect(exam.page.locator(f".opt[data-value={want}]")).to_have_attribute("aria-pressed", "true")
    exam.press("e")
    exam.wait(0.5)
    assert exam.stored() == "A"


def test_letters_do_nothing_in_a_number_question(exam):
    exam.go(21)
    exam.press("a")
    assert exam.page.evaluate("document.activeElement.tagName") != "INPUT"
    box = exam.page.locator(".q-number input")
    box.press_sequentially("1a2b")
    assert box.input_value() == "12" and exam.stored(21) == "12"


def test_waking_shows_what_was_answered_elsewhere(exam):
    exam.pick("A")
    exam.expect_status("Saved")
    exam.server.put(1, "C", exam.server.now() + 60_000)
    exam.wake()
    expect(exam.page.locator(".opt[data-value=C]")).to_have_attribute("aria-pressed", "true")
    exam.click("Mark for review")
    exam.wait(0.8)
    assert exam.stored() == "C" and exam.palette(1) == "marked-answered"


def test_marking_an_out_of_date_question_keeps_the_newer_answer(exam):
    exam.pick("A")
    exam.expect_status("Saved")
    exam.server.put(1, "C", exam.server.now() + 60_000)
    exam.click("Mark for review")
    expect(exam.page.locator(".opt[data-value=C]")).to_have_attribute("aria-pressed", "true")
    assert exam.stored() == "C"


def test_thousands_comma_is_not_guessed_at(exam):
    exam.go(21)
    box = exam.page.locator(".q-number input")
    box.press_sequentially("1,234")
    exam.expect_text("Type the number without commas.")
    exam.wait(0.6)
    assert exam.stored(21) == ""
    exam.go(22); exam.go(21)
    assert box.input_value() == "1,234"
    box.fill("1234")
    exam.wait(0.6)
    assert exam.stored(21) == "1234"


def test_short_screens_leave_room_for_the_question(exam):
    for width, height in [(320, 256), (640, 360)]:
        exam.page.set_viewport_size({"width": width, "height": height})
        exam.page.evaluate("scrollTo(0, 200)")
        taken = exam.page.evaluate("[...document.querySelectorAll('.exam-bar, .exam-buttons')].filter(e => ['sticky', 'fixed'].includes(getComputedStyle(e).position)).reduce((n, e) => n + e.offsetHeight, 0)")
        assert taken <= 48, (width, height)
        assert sideways(exam.page) <= 0


def test_key_pick_is_spoken(exam):
    exam.press("b")
    expect(exam.page.locator("[data-say]")).to_have_text("Option B picked")


def test_wrong_account_is_named(exam):
    exam.fail_saves(404)
    exam.pick("A")
    exam.expect_text("This paper belongs to another account.")


def test_maths_in_one_option_never_takes_another_options_click(exam):
    """KaTeX draws roots and long arrows with invisible boxes much taller than the line, which lay over the option above."""
    exam.page.evaluate(r"""async () => {
      const { optionButtons, drawMaths, make } = await import('/static/js/question.js');
      const tall = String.raw`\(\sqrt{\frac{a^2 + b^2}{c}}\) and \(\xrightarrow[below]{above}\) and \(\overrightarrow{AB}\)`;
      window.picked = [];
      const card = make('article', { className: 'q', 'data-card': '' }, optionButtons([tall, tall, tall, tall], 'x', v => window.picked.push(v)));
      document.querySelector('[data-question]').replaceChildren(card); await drawMaths(card); }""")
    for width in (390, 1440):
        exam.page.set_viewport_size({"width": width, "height": 900})
        wrong = exam.page.evaluate("""() => { const bad = new Set(); for (const b of document.querySelectorAll('.opt')) { const r = b.getBoundingClientRect();
          for (let x = r.left + 3; x < r.right; x += 6) for (let y = r.top + 3; y < r.bottom; y += 6) { const o = document.elementFromPoint(x, y)?.closest('.opt'); if (o && o !== b) bad.add(b.dataset.value + ' is under ' + o.dataset.value); } } return [...bad]; }""")
        assert wrong == [], width


# ---- Maths that does not load. A formula without its styles reads wrong (1/2 as "21"), so nothing may be drawn. ----

def break_maths(exam, file, how="abort"):
    """Makes one of the maths files fail on a freshly loaded page, until the returned function is called."""
    fail = {"abort": lambda r: r.abort(), "error": lambda r: r.fulfill(status=500, body=""), "empty": lambda r: r.fulfill(content_type="text/css", body=""), "empty script": lambda r: r.fulfill(content_type="text/javascript", body="")}[how]
    state = {"broken": True}
    exam.page.route(f"**/{file}*", lambda r: fail(r) if state["broken"] else r.fallback())
    exam.page.reload()
    exam.page.wait_for_selector(".q")
    exam.go(maths_questions(exam)[0])
    return lambda: state.update(broken=False)


def maths_questions(exam):
    """The numbers of the questions with a fraction in them."""
    return exam.page.evaluate(r"JSON.parse(document.querySelector('#exam-data').textContent).questions.flatMap((q, i) => (q.options.length && /\\frac/.test(q.stem + q.options.join('')) ? [i + 1] : []))")


@pytest.mark.parametrize("file, how", [("katex.min.css", "abort"), ("katex.min.css", "error"), ("katex.min.css", "empty"), ("katex.min.js", "abort"), ("katex.min.js", "error"), ("auto-render.min.js", "abort"), ("auto-render.min.js", "empty script")])
def test_maths_that_does_not_load_is_said_and_can_be_tried_again(exam, file, how):
    mend = break_maths(exam, file, how)
    exam.expect_text("Maths did not load")
    assert exam.page.locator(".katex").count() == 0
    exam.pick("B")
    mend()
    exam.click("Try again")
    exam.page.wait_for_selector(".q .katex")
    expect(exam.page.get_by_text("Maths did not load")).to_have_count(0)
    half = exam.page.locator(".q .mfrac").first.bounding_box()
    assert half["height"] > half["width"] * 0.8, "drawn with its styles, one number above the other"
    exam.expect_status("Saved"); assert exam.stored(maths_questions(exam)[0]) == "B"


@pytest.mark.parametrize("file", ["katex.min.css", "katex.min.js"])
def test_maths_that_never_loads_is_never_drawn_wrong(exam, file):
    break_maths(exam, file)
    exam.expect_text("Maths did not load")
    exam.click("Try again")
    exam.page.wait_for_timeout(600)
    exam.expect_text("Maths did not load")
    assert exam.page.locator(".katex").count() == 0


def test_one_retry_mends_the_questions_drawn_ahead(exam):
    mend = break_maths(exam, "katex.min.js")
    exam.expect_text("Maths did not load")
    exam.page.wait_for_timeout(700)  # the next question has been prepared meanwhile, without maths
    mend()
    exam.click("Try again")
    exam.page.wait_for_selector(".q .katex")
    exam.go(maths_questions(exam)[1])
    exam.page.wait_for_selector(".q .katex")
    assert exam.page.get_by_text("Maths did not load").count() == 0


@pytest.mark.parametrize("key", ["b", "ArrowRight"])
def test_keys_do_nothing_while_the_first_question_is_hidden(exam, key):
    number = maths_questions(exam)[0]
    exam.go(number)
    exam.page.route("**/katex*.js*", lambda r: (exam.page.wait_for_timeout(1200), r.fallback()))
    exam.page.goto(exam.page.url, wait_until="commit")
    exam.page.reload(wait_until="commit")
    exam.page.wait_for_selector(".settling .opt", state="attached")
    exam.page.keyboard.press(key)
    exam.page.wait_for_selector(".q", state="visible")
    exam.page.wait_for_timeout(300)
    assert exam.page.locator(".opt[aria-pressed=true]").count() == 0 and exam.question_number() == number
    exam.page.keyboard.press("b")
    exam.expect_status("Saved")
    assert exam.stored(number) == "B"



@pytest.mark.parametrize("name", ["Clear answer", "Mark for review", "Save and next"])
def test_buttons_do_nothing_while_the_first_question_is_hidden(exam, name):
    number = maths_questions(exam)[0]
    exam.go(number); exam.pick("B"); exam.expect_status("Saved")
    exam.page.route("**/katex*.js*", lambda r: (exam.page.wait_for_timeout(1200), r.fallback()))
    exam.page.reload(wait_until="commit")
    exam.page.wait_for_selector(".settling .opt", state="attached")
    exam.page.evaluate("name => [...document.querySelectorAll('.exam-buttons button')].find(b => b.textContent.trim() === name).click()", name)
    exam.page.wait_for_selector(".q", state="visible")
    exam.page.wait_for_timeout(300)
    assert exam.question_number() == number and exam.stored(number) == "B"
    assert exam.page.locator(".opt[aria-pressed=true]").count() == 1
    assert exam.page.locator("[data-do=mark]").get_attribute("aria-pressed") == "false"

def test_exam_has_the_remaining_maths_fonts(exam):
    exam.page.wait_for_timeout(3500)
    there = exam.page.evaluate("[...document.fonts].filter(f => f.status === 'loaded').map(f => f.family.replace(/\"/g, '') + ' ' + f.weight)")
    for font in ("KaTeX_Size3 400", "KaTeX_Size4 400", "KaTeX_AMS 400", "KaTeX_Main 700", "KaTeX_Caligraphic 400"): assert font in there, there
