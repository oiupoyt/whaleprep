import pytest
from playwright.sync_api import sync_playwright

from mock import Site


@pytest.fixture(scope="session")
def browser():
    with sync_playwright() as p:
        b = p.chromium.launch()
        yield b
        b.close()


@pytest.fixture
def site():
    s = Site()
    yield s
    s.close()


@pytest.fixture
def tab(browser, site):
    """tab(path, width, height) opens a page and fails the test if it logs an error."""
    contexts, problems = [], []

    def open_tab(path, width=390, height=844, **options):
        context = browser.new_context(viewport={"width": width, "height": height}, **options)
        contexts.append(context)
        page = context.new_page()
        page.on("pageerror", lambda e: problems.append(str(e)))
        page.on("console", lambda m: problems.append(m.text) if m.type == "error" and "Failed to load resource" not in m.text else None)
        page.goto(site.origin + path)
        return page

    open_tab.problems = problems
    yield open_tab
    for c in contexts:
        c.close()
    assert problems == []
