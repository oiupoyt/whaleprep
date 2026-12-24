#!/usr/bin/env python3
"""Draws every WhalePrep logo file from one outline. The map draws the same outline in static/js/sea.js. Run it from the repo's root after changing a number here.

The mark sits on a 128 grid of 8s and uses only straight lines and quarter circles, so it matches the Jost lettering.
Needs Playwright with Chromium for the PNG files.
"""
import functools, http.server, threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEEP, LAGOON, FOAM, ABYSS, LIGHT = "#0b5388", "#5cc3cb", "#f1fafa", "#06283d", "#ffc93c"
BODY = "M16 48H72A16 16 0 0 0 88 32H72V12A20 20 0 0 1 92 32A20 20 0 0 1 112 12V32H96V48A64 64 0 0 1 32 112H16Z"
BELLY = "M16 80H64A32 32 0 0 1 32 112H16Z"


def mark(body, belly, eye, r=4.5):
    return f'<path fill="{body}" d="{BODY}"/><path fill="{belly}" d="{BELLY}"/><circle cx="34" cy="64" r="{r}" fill="{eye}"/>'


def svg(inside, box="0 0 128 128"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}">{inside}</svg>\n'


tile = f'<path fill="{DEEP}" d="M0 0h128v128H0z"/>'
files = {
    "static/logo.svg": svg(tile + mark(FOAM, LAGOON, DEEP)),
    "static/favicon.svg": svg(tile + mark(FOAM, LAGOON, DEEP, 7), "4 0 120 120"),
    "docs/brand/mark-on-dark.svg": svg(mark(FOAM, LAGOON, DEEP), "16 12 96 100"),
    "docs/brand/mark-on-light.svg": svg(mark(DEEP, LAGOON, FOAM), "16 12 96 100"),
}
CARD = """<div id="{id}" style="width:{w}px;height:{h}px;background:{bg};display:flex;align-items:center;justify-content:space-between;padding:0 {pad}px;box-sizing:border-box">
<div><div style="font:800 {t}px/1 Jost;letter-spacing:-.025em;color:{fg}">WhalePrep</div>
<div style="font:600 {s}px/1.3 'Source Sans 3';color:{sub};margin-top:{g}px;max-width:{m}px">Practise real JEE Main questions, with the working</div>
<div style="display:inline-block;margin-top:{g2}px;background:{y};color:{ink};font:700 {u}px/1 Jost;padding:{p}px {p2}px">whaleprep.oiupoyt.space</div></div>
<img src="/docs/brand/mark-on-dark.svg" style="height:{i}px;display:block"></div>"""


def pictures():
    from playwright.sync_api import sync_playwright
    look = dict(bg=DEEP, fg=FOAM, sub="#bdeceb", y=LIGHT, ink=ABYSS)
    page = "<!doctype html><meta charset=utf-8><link rel=stylesheet href=/static/css/base.css><style>body{margin:0}</style>"
    page += CARD.format(id="share", w=1200, h=630, pad=88, t=112, s=38, g=22, g2=40, m=520, u=32, p=20, p2=26, i=400, **look)
    page += CARD.format(id="banner", w=1280, h=400, pad=80, t=96, s=32, g=16, g2=28, m=460, u=28, p=17, p2=22, i=264, **look)
    page += '<img id="touch" src="/static/logo.svg" style="width:180px;display:block"><img id="tab" src="/static/favicon.svg" style="width:48px;display:block">'
    temporary = ROOT / "docs/brand/_page.html"
    temporary.write_text(page)
    quiet = type("Quiet", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(quiet, directory=ROOT))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            view = browser.new_page(viewport={"width": 1300, "height": 1400})
            view.goto(f"http://127.0.0.1:{server.server_port}/docs/brand/_page.html", wait_until="networkidle")
            view.evaluate("document.fonts.ready")
            for name, path in {"share": "static/share.png", "banner": "docs/images/banner.png", "touch": "static/apple-touch-icon.png", "tab": "static/favicon.png"}.items():
                view.locator("#" + name).screenshot(path=ROOT / path)
            browser.close()
    finally:
        server.shutdown()
        temporary.unlink()


if __name__ == "__main__":
    for path, text in files.items():
        (ROOT / path).write_text(text)
    pictures()
