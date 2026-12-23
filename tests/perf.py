"""How fast pages are on a slow phone: 4 times slower processor, 1.6 Mbit/s, 150 ms, with an empty cache, coming from
the home page, and on a second visit.
Pages go through a small HTTP/2 front, because that is how the live site reaches phones. Needs node and openssl.

    .venv/bin/python tests/perf.py --bin target/release/whaleprep --bank bank.db [--static static] [--runs 3] [--json out.json]

Times are milliseconds from the tap, the middle one of several runs:
  first paint   something is on the screen
  question      the first question is readable: its maths is drawn and the maths fonts are there
  largest       Largest Contentful Paint
  busy          how long scripts kept the phone from answering a tap (time over 50 ms, added up)
  shift         Cumulative Layout Shift: how much the page jumped. Under 0.1 is good, 0 is still.
"""
import argparse
import base64
import hashlib
import json
import os
import socket
import sqlite3
import statistics
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

WATCH = """
window.perf = { lcp: 0, busy: 0, shift: 0, shifts: [], question: 0 };
const on = (type, f) => new PerformanceObserver(l => l.getEntries().forEach(f)).observe({ type, buffered: true });
on('largest-contentful-paint', e => { perf.lcp = e.startTime; });
on('longtask', e => { perf.busy += Math.max(0, e.duration - 50); });
on('layout-shift', e => { if (!e.hadRecentInput) { perf.shift += e.value; perf.shifts.push([Math.round(e.startTime), +e.value.toFixed(3), ...e.sources.map(s => s.node?.className || s.node?.nodeName)]); } });
const raw = /\\\\\\(|\\$\\$/;
(function look() {
  const q = document.querySelector('.q .q-stem');
  if (q && q.checkVisibility({ visibilityProperty: true }) && ![...document.querySelectorAll('.q .q-stem, .q .opt')].some(e => raw.test(e.innerText)) && ![...document.fonts].some(f => f.family.includes('KaTeX') && f.status === 'loading')) requestAnimationFrame(() => { perf.question = performance.now(); });
  else requestAnimationFrame(look);
})();
"""
READ = """() => { const n = performance.getEntriesByType('navigation')[0], r = performance.getEntriesByType('resource'), sent = r.filter(x => x.transferSize > 0);
  return { 'first paint': Math.round(performance.getEntriesByName('first-contentful-paint')[0]?.startTime || 0), question: Math.round(perf.question), largest: Math.round(perf.lcp), busy: Math.round(perf.busy), shift: +perf.shift.toFixed(3),
    files: sent.length + 1, KB: Math.round((n.transferSize + sent.reduce((s, x) => s + x.transferSize, 0)) / 1024), shifts: perf.shifts, list: r.map(x => [Math.round(x.startTime), Math.round(x.responseEnd), Math.round(x.transferSize / 1024), x.name.split('/static/').pop().split('?')[0]]) }; }"""


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Server:
    def __init__(self, binary, bank, static):
        self.folder = tempfile.TemporaryDirectory(prefix="whaleprep-perf-")
        inner, outer = free_port(), free_port()
        address, inside = f"127.0.0.1:{inner}", f"http://127.0.0.1:{inner}"
        self.origin = f"https://127.0.0.1:{outer}"
        env = {**os.environ, "WHALEPREP_ADDR": address, "WHALEPREP_DB": self.folder.name + "/app.db", "WHALEPREP_BANK": str(Path(bank).resolve()), "WHALEPREP_STATIC": str(Path(static).resolve()), "WHALEPREP_TEST_LOGIN": "1", "WHALEPREP_ORIGIN": self.origin}
        self.process = subprocess.Popen([Path(binary).resolve()], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(200):
            try:
                urllib.request.urlopen(inside + "/healthz", timeout=1)
                break
            except OSError:
                time.sleep(0.05)
        else:
            raise RuntimeError("the server did not start")
        key, cert = self.folder.name + "/key.pem", self.folder.name + "/cert.pem"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "2", "-subj", "/CN=127.0.0.1", "-keyout", key, "-out", cert], check=True, capture_output=True)
        public = subprocess.run(["openssl", "x509", "-in", cert, "-pubkey", "-noout"], check=True, capture_output=True).stdout
        der = subprocess.run(["openssl", "pkey", "-pubin", "-outform", "der"], input=public, check=True, capture_output=True).stdout
        self.pin = base64.b64encode(hashlib.sha256(der).digest()).decode()
        self.front = subprocess.Popen(["node", str(Path(__file__).with_name("perf_front.mjs")), str(outer), str(inner), key, cert], stdout=subprocess.PIPE)
        self.front.stdout.readline()

    def close(self):
        for process in (self.front, self.process):
            process.terminate()
            process.wait()
        self.folder.cleanup()


def load(browser, cookies, url, before=None):
    """One visit. `before` is a page opened first, whose files are then in the browser's cache."""
    context = browser.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2, is_mobile=True, has_touch=True)
    context.add_cookies(cookies)
    for at in [before, url] if before else [url]:
        page = context.new_page()
        tool = context.new_cdp_session(page)
        tool.send("Network.enable")
        tool.send("Network.emulateNetworkConditions", {"offline": False, "latency": 150, "downloadThroughput": 200_000, "uploadThroughput": 90_000})
        tool.send("Emulation.setCPUThrottlingRate", {"rate": 4})
        page.add_init_script(WATCH)
        page.goto(at)
        page.wait_for_load_state("networkidle")
        page.wait_for_timeout(1500 if at == url else 5000)  # a student looks at the home page for a few seconds
        result = page.evaluate(READ)
        page.close()
    context.close()
    return result


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--bin", required=True)
    ask.add_argument("--bank", required=True)
    ask.add_argument("--static", default="static")
    ask.add_argument("--runs", type=int, default=3)
    ask.add_argument("--json")
    ask.add_argument("--files", action="store_true", help="list every file of the exam's first visit")
    want = ask.parse_args()
    # A published paper that opens with maths and has figures, the same one every time.
    bank = sqlite3.connect(f"file:{Path(want.bank).resolve()}?mode=ro", uri=True)
    paper, = bank.execute(r"""SELECT p.id FROM papers p JOIN questions q ON q.paper_id=p.id WHERE p.published=1 AND q.paper_ord=(SELECT min(paper_ord) FROM questions WHERE paper_id=p.id) AND q.stem LIKE '%\(%' AND q.stem NOT LIKE '%<img%'
        AND q.options LIKE '%\(%' AND (SELECT count(*) FROM questions f WHERE f.paper_id=p.id AND f.stem||f.options LIKE '%<img%')>=8 ORDER BY p.date DESC, p.shift DESC LIMIT 1""").fetchone()
    server = Server(want.bin, want.bank, want.static)
    out = {}
    try:
        with sync_playwright() as p:
            # Trusted by its fingerprint: with certificate errors merely ignored, Chromium would cache nothing.
            browser = p.chromium.launch(args=[f"--ignore-certificate-errors-spki-list={server.pin}"])
            student = browser.new_context(ignore_https_errors=True)
            post = lambda path, **body: student.request.post(server.origin + path, headers={"origin": server.origin}, max_redirects=0, **body)
            post("/test-login", data={"name": "Perf"}); post("/welcome", form={"unit": "2"})
            pages = {"front page": ("/", False), "home": ("/", True), "practice": (post("/practice", form={"unit": "2"}).headers["location"], True), "exam": (post(f"/papers/real/{paper}").headers["location"], True)}
            print(f"{'':12}{'cache':10}" + "".join(f"{k:>13}" for k in ("first paint", "question", "largest", "busy", "shift", "files", "KB")))
            for name, (path, member) in pages.items():
                for how, before in ("empty", None), ("from home", "/"), ("second", path):
                    if path == "/" and before == "/" and how != "second": continue
                    runs = [load(browser, student.cookies() if member else [], server.origin + path, before and server.origin + before) for _ in range(want.runs)]
                    middle = {k: statistics.median(r[k] for r in runs) for k in runs[0] if k not in ("shifts", "list")}
                    out[f"{name}, {how}"] = middle | {"shifts": runs[0]["shifts"]}
                    print(f"{name:12}{how:10}" + "".join(f"{v:>13g}" for v in middle.values()), flush=True)
                    if want.files and name == "exam" and how == "empty":
                        for row in runs[0]["list"]: print("   ", *row)
            browser.close()
    finally:
        server.close()
    if want.json:
        Path(want.json).write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
