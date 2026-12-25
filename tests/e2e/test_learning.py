"""Home, practice, mistakes and the front page. The first seven tests are the plan's."""
import re

import pytest
from playwright.sync_api import expect

from real import BINARY


@pytest.fixture
def page(learner):
    s = learner()
    s.server.signed_in = False
    s.page.goto_text = lambda path: (s.open(path), s.page.locator("body").inner_text())[1]
    s.page.student = s
    return s.page


def test_first_visit(new_student): new_student.choose_class("12"); new_student.choose_units(3); new_student.expect_text("Start 10 questions")
def test_practice_loop(student): student.start(); student.pick_wrong(); student.expect_text("Not quite"); student.expect_solution(); student.finish(); student.expect_text("back tomorrow")
def test_island_grows(student): before = student.stage("Unit 1"); student.practise("Unit 1", right=10); assert student.stage("Unit 1") > before
def test_list_view_matches_map(student): assert student.list_names() == student.map_names()
def test_pick_island_by_keyboard(student): student.focus_island("Unit 2"); student.press("Enter"); student.expect_heading("Unit 2")
def test_empty_mistakes(new_student): new_student.open("/mistakes"); new_student.expect_text("No mistakes to retry")
def test_landing_has_no_fake_numbers(page): assert "students" not in page.goto_text("/")


def sideways(page): return page.evaluate("document.documentElement.scrollWidth - innerWidth")


# ---- First visit ----

def test_class_11_sees_only_its_chapters(new_student):
    page = new_student.page
    assert page.locator("[data-unit]:visible").count() == 6
    new_student.choose_class("11")
    assert page.locator("[data-unit]:visible").count() == 3
    new_student.choose_class("12")
    assert page.locator("[data-unit]:visible").count() == 6


def test_a_hidden_chapter_is_not_sent(new_student):
    page = new_student.page
    new_student.choose_class("12")
    page.locator("[data-unit]").nth(1).click()
    new_student.choose_class("11")
    page.locator("[data-unit]:visible").nth(0).click()
    page.get_by_role("button", name="Continue").click()
    page.wait_for_selector("#sea")
    assert new_student.server.posts[-1][1]["unit"] == ["1"]


def test_three_chapters_at_most(new_student):
    page = new_student.page
    for i in range(3): page.locator("[data-unit]").nth(i).click()
    new_student.expect_text("3 of 3 picked")
    assert page.locator("[data-unit] input").nth(3).is_disabled()
    page.locator("[data-unit]").nth(0).click()
    assert page.locator("[data-unit] input").nth(3).is_enabled()


def test_continue_with_nothing_picked_explains(new_student):
    new_student.choose_class("12")
    new_student.page.get_by_role("button", name="Continue").click()
    new_student.expect_text("Pick one to three chapters.")
    assert new_student.page.get_by_role("radio", name="Class 12", exact=True).is_checked()


def test_welcome_can_be_skipped(new_student):
    new_student.page.get_by_role("button", name="Skip for now").click()
    new_student.expect_text("Start 10 questions")


# ---- Home ----

def test_other_subjects(student):
    student.home()
    student.page.get_by_role("button", name="Chemistry", exact=True).click()
    student.expect_heading("Chemistry")
    assert [b.get_attribute("aria-label") for b in student.page.locator(".sea-stop").all()] == ["Unit 3, not started", "Chemical Thermodynamics, not started"]
    assert student.page.locator(".boat").count() == 0
    student.stop("Chemical Thermodynamics").click()
    student.page.get_by_role("button", name="Start 10 questions").click()
    student.page.wait_for_selector(".q")
    assert student.server.posts[-1] == ("/practice", {"unit": ["4"]})


def test_growth_is_shown_on_return(student):
    student.stage("Unit 2")
    student.practise("Unit 2", right=10)
    student.page.get_by_role("link", name="Back to the map").click()
    student.expect_text("Unit 2 is on the map.")
    expect(student.page.locator(".sea-stop[data-unit='2']")).to_have_attribute("aria-label", "Unit 2, lighthouse lit, 100% right lately, 10 questions tried, you are here")
    student.page.reload()
    student.page.wait_for_selector(".sea-stop")
    student.page.wait_for_timeout(900)
    assert not student.page.get_by_text("is on the map").is_visible()


def end_session(student, unit, right):
    student.practise(unit, right=right)
    student.page.get_by_role("link", name="Back to the map").click()
    student.page.wait_for_selector("#sea[data-settled]")
    note = student.page.locator("[data-grew]")
    return note.inner_text() if note.is_visible() else ""


def test_what_the_map_says_after_a_session(student):
    student.home()
    assert end_session(student, "Unit 2", 0) == "Unit 2 is on the map."
    assert end_session(student, "Unit 2", 10) == "Unit 2 has grown: greenery."
    assert end_session(student, "Unit 2", 10) == "Unit 2 has grown: lighthouse lit."
    assert end_session(student, "Unit 2", 0) == ""


def test_week_can_be_read_on_a_phone(learner):
    s = learner(390); s.home()
    expect(s.page.locator(".top-slot").get_by_text(re.compile("^[03] of 5"))).to_be_visible()
    assert s.page.evaluate("document.documentElement.scrollWidth <= innerWidth")


def test_session_ends_with_the_island_and_what_comes_back(student):
    student.practise("Unit 2", right=7)
    end = student.page.locator("[data-summary]")
    expect(end.get_by_role("heading", level=1)).to_have_text("7 of 10 right")
    assert [" ".join(c.split()) for c in end.locator("figure figcaption").all_inner_texts()] == ["Before Not started", "Now Lighthouse lit"]
    rows = end.locator("[data-back] li")
    assert rows.count() == 3
    for row in rows.all(): assert re.search(r"The energy of one photon|If liquid with refractive|The figure shows a ray", row.inner_text())
    assert end.locator(".btn-main").count() == 1
    before = end.locator("figure").inner_text()
    student.page.reload(); student.page.wait_for_selector("[data-summary]")
    assert end.locator("figure").inner_text() == before and rows.count() == 3


def test_session_without_a_change_shows_one_island(student):
    student.practise("Unit 2", right=10); student.practise("Unit 2", right=10)
    expect(student.page.locator("[data-summary] figure svg")).to_have_count(1)
    student.expect_text("Unit 2 still has its lighthouse.")


def test_mistakes_row(student):
    student.home(); student.expect_text("Nothing to retry today")
    student.server.due = [1, 2]
    student.home(); student.expect_text("2 mistakes to retry")


def test_growth_is_not_compared_with_the_last_student(student):
    student.stage("Unit 2")
    student.page.context.route("https://accounts.google.com/**", lambda r: r.fulfill(content_type="text/javascript", body="window.google = { accounts: { id: { initialize() {}, renderButton() {} } } }"))
    if BINARY: return  # the test server has no Google sign-in
    student.open("/sign-in"); student.page.wait_for_timeout(300)
    assert student.page.evaluate("sessionStorage.getItem('wp-sea')") is None


# ---- Practice ----

def test_choosing_a_chapter_from_the_practice_page(student):
    student.open("/practice")
    student.page.get_by_role("button", name="Unit 5").click()
    student.page.wait_for_selector(".q")
    assert student.server.posts[-1] == ("/practice", {"unit": ["5"]})


def test_retrying_from_practice_and_mistakes(student):
    student.server.due = [1, 2, 3]
    for path in ("/practice", "/mistakes"):
        student.open(path)
        student.page.get_by_role("button", name="Retry 3 mistakes").click()
        student.page.wait_for_selector(".q")
        assert student.server.posts[-1] == ("/practice", {"source": ["retry"]})
        expect(student.page.locator("[data-at]")).to_have_text("1 of 3")


def test_solution_is_not_on_the_page_before_answering(student):
    student.start()
    assert "FIXTURE-SOLUTION" not in student.page.content()


def test_answer_is_marked_in_words(student):
    student.start_with_options(); student.pick_wrong()
    expect(student.page.locator(".opt.good b")).to_have_text("Correct")
    expect(student.page.locator(".opt.bad b")).to_have_text("Your answer")
    student.expect_text("Not quite. The answer is B.")
    student.expect_text("This one is back tomorrow.")
    student.page.locator(".opt[data-value=C]").click(force=True)
    assert len([p for p in student.server.posts if "/answer" in p[0]]) == 1


def test_reason_is_one_tap(student):
    student.start(); student.pick_wrong()
    b = student.page.get_by_role("button", name="Misread it")
    b.click()
    expect(b).to_have_attribute("aria-pressed", "true")
    assert list(student.server.reasons.values()) == ["misread"]
    student.next(); student.pick()
    assert student.page.get_by_role("button", name="Misread it").count() == 0


def test_reason_that_fails_is_not_shown_as_kept(student):
    student.start(); student.pick_wrong()
    student.server.fail = 500
    b = student.page.get_by_role("button", name="Guessed")
    b.click()
    student.expect_text("That did not save. Tap it again.")
    expect(b).to_have_attribute("aria-pressed", "false")


def test_reload_carries_on(student):
    student.start(); student.pick_wrong(); student.next(); student.pick()
    student.page.reload()
    student.page.wait_for_selector(".q")
    expect(student.page.locator("[data-at]")).to_have_text("3 of 10")


def test_lost_connection_does_not_lose_the_answer(student):
    student.start_with_options()
    student.page.context.set_offline(True)
    student.page.click(".opt[data-value=B]")
    student.expect_text("Could not reach WhalePrep, so this is not marked yet.")
    student.page.context.set_offline(False)
    student.page.locator("[data-trouble] button").click()
    student.expect_text("Correct.")


def test_answer_saved_but_reply_lost(student):
    student.start_with_options()
    student.page.route("**/api/practice/**", lambda r: (r.fetch(), r.abort()))
    student.page.click(".opt[data-value=A]")
    student.expect_text("not marked yet")
    student.page.unroute("**/api/practice/**")
    student.page.locator("[data-trouble] button").click()
    student.expect_text("Not quite. The answer is B.")


def test_signed_out_during_practice(student):
    student.start_with_options(); student.server.fail = 401
    student.page.click(".opt[data-value=B]")
    expect(student.page.get_by_role("link", name="Sign in again")).to_have_attribute("href", "/sign-in?next=%2Fpractice%2F" + student.page.url.split("/")[-1])


def test_keyboard_practice(student):
    student.start_with_options(); student.press("2"); student.expect_text("Correct.")
    here = student.page.locator("[data-at]").inner_text()
    student.press("Enter")
    expect(student.page.locator("[data-at]")).not_to_have_text(here)


def test_enter_moves_on_after_a_reason(student):
    student.start_with_options()
    here = student.page.locator("[data-at]").inner_text()
    student.press("a")
    student.expect_text("Not quite.")
    assert student.page.evaluate("document.activeElement.matches('[data-feedback]')")
    b = student.page.get_by_role("button", name="Guessed")
    b.focus(); student.press("Enter")
    expect(b).to_have_attribute("aria-pressed", "true")
    student.press("Enter")
    expect(student.page.locator("[data-at]")).not_to_have_text(here)


def test_practice_keys_take_letters_too(student):
    student.start_with_options()
    assert student.page.locator(".opt > i").all_inner_texts() == ["A", "B", "C", "D"]
    student.press("b"); student.expect_text("Correct.")


def test_number_question(student):
    student.start()
    while not student.page.locator(".q-number").count(): student.next()
    student.page.locator(".q-number input").fill("abc")
    student.page.get_by_role("button", name="Check answer").click()
    student.expect_text("Enter a number, such as 12 or 3.5")
    student.pick(right=False)
    student.expect_text("Not quite. The answer is 2.48.")


def test_thousands_comma_in_practice(student):
    student.start()
    while not student.page.locator(".q-number").count(): student.next()
    student.page.locator(".q-number input").fill("1,234")
    student.page.get_by_role("button", name="Check answer").click()
    student.expect_text("Type the number without commas.")


def test_skipped_questions_can_be_picked_up(student):
    student.start(); student.next(); student.next()
    for _ in range(8): student.pick(); student.next()
    student.expect_text("8 of 8 right")
    student.page.get_by_role("button", name="Do the 2 you skipped").click()
    expect(student.page.locator("[data-at]")).to_have_text("1 of 10")


def test_clock_is_off_until_asked(student):
    student.start()
    clock = student.page.locator("[data-clock]")
    assert not clock.is_visible()
    student.page.get_by_role("button", name="Show clock").click()
    expect(clock).to_be_visible()
    student.page.reload(); student.page.wait_for_selector(".q")
    expect(clock).to_be_visible()


# ---- Front page and sign-in ----

def test_sample_question_without_an_account(page):
    page.goto_text("/")
    page.click(".opt[data-value=A]")
    page.student.expect_text("Not quite. The answer is B.")
    page.student.expect_solution()
    assert page.student.server.posts == []
    assert page.get_by_role("link", name="Sign in to start").first.get_attribute("href") == "/sign-in"


def test_front_page_counts_come_from_the_server(page):
    text = page.goto_text("/")
    if BINARY:
        assert "COUNT-" not in text and re.search(r"\d+ questions", text) and re.search(r"\d+ full paper", text)
        return
    for word in ("COUNT-QUESTIONS", "COUNT-PAPERS", "COUNT-SAMPLE-PAPER", "FIRST-YEAR to LAST-YEAR"): assert word in text


def test_sign_in_not_set_up(page):
    page.student.server.sign_in_ready = False
    text = page.goto_text("/sign-in")
    assert "Sign-in is not set up yet" in text and page.locator("#google-button").count() == 0


@pytest.mark.parametrize("path", ["/", "/practice", "/mistakes", "/practice/"])
def test_pages_fit(learner, width, path):
    s = learner(width)
    if path == "/practice/": path += s.server.begin(3)
    s.server.due = [1, 2]; s.server.later = [("tomorrow", 4)]
    s.open(path); s.page.wait_for_timeout(300)
    assert sideways(s.page) <= 0
    s.server.signed_in = False
    s.open("/"); s.page.wait_for_timeout(300)
    assert sideways(s.page) <= 0


@pytest.mark.skipif(bool(BINARY), reason="needs made-up dates")
def test_words_for_a_right_retry(student):
    student.server.due = [1, 2]
    student.server.back_when_right = "in 3 days"
    student.open("/mistakes"); student.page.get_by_role("button", name="Retry 2 mistakes").click()
    student.page.wait_for_selector(".q"); student.pick()
    student.expect_text("One more time to be sure: it is back in 3 days.")
    student.server.back_when_right = "tomorrow"
    student.next(); student.pick()
    student.expect_text("It is back tomorrow.")
    assert student.page.locator("[data-feedback]").get_by_text("One more time").count() == 0
    student.next()
    student.expect_text("1 question is back in 3 days, one last time."); student.expect_text("1 question is back tomorrow.")


@pytest.mark.skipif(bool(BINARY), reason="sets its own question text")
def test_a_long_formula_at_the_end_of_a_session_fits(learner, monkeypatch):
    import mock_learn
    monkeypatch.setattr(mock_learn, "STEMS", [r"<p>\(\underbrace{" + "x" * 160 + r"}_{n}\) is</p>"] * 3)
    for width in (390, 1440):
        s = learner(width)
        s.start(); s.pick_wrong()
        for _ in range(9): s.next(); s.pick()
        s.next(); s.page.wait_for_selector("[data-back] .katex"); s.page.wait_for_timeout(200)
        assert sideways(s.page) <= 0, width


def slow_maths(page, ms=1200):
    """Maths files arrive late, so the first question stays hidden for a while."""
    page.route("**/katex*.js*", lambda r: (page.wait_for_timeout(ms), r.fallback()))


@pytest.mark.parametrize("key", ["b", "2", "Enter", "ArrowRight"])
def test_keys_do_nothing_while_the_question_is_hidden(student, key):
    """An answer in practice is marked for good, so it must not come from a key pressed before the question can be read."""
    # The page opens on the first question, so that one needs options and maths to wait for.
    for _ in range(40):
        student.start()
        if student.page.locator(".opt").count() and student.page.locator(".q .katex").count(): break
    where = student.page.url
    slow_maths(student.page)
    student.page.goto(where, wait_until="commit")
    student.page.wait_for_selector(".settling .opt", state="attached")
    at = student.page.locator("[data-at]").inner_text()
    student.page.keyboard.press(key)
    student.page.wait_for_selector(".q", state="visible")
    student.page.wait_for_timeout(400)
    assert student.page.locator("[data-feedback]").count() == 0 and student.page.locator(".opt[aria-pressed=true]").count() == 0
    assert student.page.locator("[data-at]").inner_text() == at
    if student.page.locator(".opt").count():
        student.press("b")
        student.page.wait_for_selector("[data-feedback]")


def test_remaining_maths_fonts_are_there_before_they_are_needed(student):
    """Large brackets, bold and symbols have fonts of their own. They must not be missing if the connection drops later."""
    student.start()
    student.page.wait_for_timeout(3500)
    student.page.context.set_offline(True)
    there = student.page.evaluate("[...document.fonts].filter(f => f.status === 'loaded').map(f => f.family.replace(/\"/g, '') + ' ' + f.weight)")
    for font in ("KaTeX_Size3 400", "KaTeX_Size4 400", "KaTeX_AMS 400", "KaTeX_Main 700", "KaTeX_Caligraphic 400"): assert font in there, there
    student.page.context.set_offline(False)


# ---- Slow and broken connections: a picked answer must never leave the student stuck at "Skip" ----

ANSWER = re.compile(r"/api/practice/[^/]+/answer")


def hold_answers(page):
    """Keeps every answer waiting until the returned function lets them through."""
    held = []
    page.route(ANSWER, lambda r: held.append(r))
    def release():
        while held: held.pop(0).continue_()
        page.unroute(ANSWER)
    return release


def test_a_slow_answer_says_so_and_lets_the_student_move_on(student):
    student.start_with_options()
    page, button = student.page, student.page.locator("[data-do=next]")
    where = page.locator("[data-at]").inner_text()
    release = hold_answers(page)
    page.locator(".opt").first.click()
    expect(button).to_have_text("Marking")
    expect(page.get_by_text("Your connection is slow")).to_be_in_viewport(timeout=5000)
    expect(button).to_have_text("Next question")
    button.click()
    expect(page.locator("[data-at]")).not_to_have_text(where)
    release()
    expect(page.locator("[data-bar]")).to_have_js_property("value", 1)  # marked after all


def test_a_failed_answer_shows_its_message_on_a_small_screen(student):
    student.page.set_viewport_size({"width": 360, "height": 560})
    student.start_with_options()
    student.page.route(ANSWER, lambda r: r.abort())
    student.page.locator(".opt").first.click()
    expect(student.page.get_by_role("button", name="Try again")).to_be_in_viewport(ratio=1)
    expect(student.page.locator("[data-do=next]")).to_have_text("Skip")
    student.page.unroute(ANSWER)
    student.page.get_by_role("button", name="Try again").click()
    student.page.wait_for_selector("[data-feedback]")


def test_the_end_waits_for_answers_still_on_their_way(student):
    student.start_with_options()
    page = student.page
    release = hold_answers(page)
    page.locator(".opt").first.click()
    expect(page.locator("[data-do=next]")).to_have_text("Next question", timeout=5000)
    for _ in range(12):
        if page.get_by_text("Marking your last answers").count(): break
        page.locator("[data-do=next]").click(); page.wait_for_timeout(120)
    expect(page.get_by_text("Marking your last answers")).to_be_visible()
    release()
    expect(page.get_by_role("heading", name=re.compile(r"of 1\b|of 10"))).to_be_visible()


def test_a_typed_number_is_checked_not_skipped(student):
    page = student.page
    for _ in range(30):
        student.start()
        while not page.locator(".q-number input").count() and page.locator("[data-do=next]").is_visible() and page.locator("[data-card]").count(): student.next(); page.wait_for_timeout(50)
        if page.locator(".q-number input").count(): break
    button = page.locator("[data-do=next]")
    page.locator(".q-number input").fill("7")
    expect(button).to_have_text("Check")
    button.click()
    page.wait_for_selector("[data-feedback]")
    page.wait_for_timeout(100)


# ---- Where a question was asked ----

def test_year_and_shift_can_be_shown_and_stay_shown(student):
    student.start_with_options()
    page, line = student.page, student.page.locator("[data-card] .q-source")
    expect(line).to_have_text("Show year and shift")
    page.get_by_role("button", name="Show year and shift").click()
    expect(line).to_contain_text(re.compile(r"JEE Main,? .*20\d\d"))
    student.pick(); student.next()
    expect(line).to_contain_text(re.compile(r"JEE Main,? .*20\d\d"))
    page.reload()
    expect(line).to_contain_text(re.compile(r"JEE Main,? .*20\d\d"))
    page.get_by_role("button", name="Hide year and shift").click()
    expect(line).to_have_text("Show year and shift")


# ---- Reporting a question ----

@pytest.mark.skipif(not BINARY, reason="needs the real server: set WHALEPREP_BIN")
def test_a_question_can_be_reported_without_answering(student):
    student.start_with_options()
    page, card = student.page, student.page.locator("[data-card]")
    choices = card.get_by_role("group", name="What is wrong with this question?")
    expect(choices).to_be_hidden()
    card.get_by_role("button", name="Report").click()
    expect(choices.get_by_role("button")).to_have_count(3)
    page.route("**/api/report", lambda r: r.abort())
    choices.get_by_role("button", name="Wrong answer").click()
    expect(card.get_by_text("That did not send. Try again.")).to_be_visible()
    page.unroute("**/api/report")
    choices.get_by_role("button", name="Wrong answer").click()
    expect(card.get_by_text("Thanks. We will check it.")).to_be_visible()
    expect(card.get_by_role("button", name="Report")).to_have_count(0)
    assert page.locator("[data-feedback]").count() == 0
    student.pick()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
