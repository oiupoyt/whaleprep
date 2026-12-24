#!/usr/bin/env python3
"""Makes the icons, the link preview and the README banner from the whale artwork beside this file.

whale-for-light.png is for light backgrounds and whale-for-dark.png for dark ones. Needs Playwright with Chromium.
"""
import functools, http.server, threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CARD = """<div id="{id}" style="width:{w}px;height:{h}px;background:#06283d;display:flex;align-items:center;justify-content:space-between;padding:0 {pad}px;box-sizing:border-box">
<div><div style="font:800 {t}px/1 Jost;letter-spacing:-.025em;color:#fff">WhalePrep</div>
<div style="font:600 {s}px/1.3 'Source Sans 3';color:#bdeceb;margin-top:{g}px;max-width:{m}px">Practise real JEE Main questions, with the working</div>
<div style="display:inline-block;margin-top:{g2}px;background:#ffc93c;color:#06283d;font:700 {u}px/1 Jost;padding:{p}px {p2}px">whaleprep.oiupoyt.space</div></div>
<img src="/docs/brand/whale-for-dark.png" style="width:{i}px;display:block"></div>"""
ICON = '<div id="{id}" style="width:{n}px;height:{n}px;background:#06283d;display:grid;place-items:center"><img src="/docs/brand/whale-for-dark.png" style="width:{i}px"></div>'
PAGE = ("<!doctype html><meta charset=utf-8><link rel=stylesheet href=/static/css/base.css><style>body{margin:0}</style>"
        + CARD.format(id="share", w=1200, h=630, pad=72, t=104, s=38, g=22, g2=40, m=500, u=32, p=20, p2=26, i=500)
        + CARD.format(id="banner", w=1280, h=400, pad=72, t=92, s=32, g=16, g2=28, m=460, u=28, p=17, p2=22, i=480)
        + ICON.format(id="touch", n=180, i=156) + ICON.format(id="tab", n=48, i=46))
OUT = {"share": "static/share.png", "banner": "docs/images/banner.png", "touch": "static/apple-touch-icon.png", "tab": "static/favicon.png"}

if __name__ == "__main__":
    from playwright.sync_api import sync_playwright
    page = ROOT / "docs/brand/_page.html"
    page.write_text(PAGE)
    quiet = type("Quiet", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(quiet, directory=ROOT))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            view = browser.new_page(viewport={"width": 1300, "height": 1400})
            view.goto(f"http://127.0.0.1:{server.server_port}/docs/brand/_page.html", wait_until="networkidle")
            for name, path in OUT.items():
                view.locator("#" + name).screenshot(path=ROOT / path)
            browser.close()
    finally:
        server.shutdown()
        page.unlink()
