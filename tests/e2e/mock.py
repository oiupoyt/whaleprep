"""A small stand-in for the server: real templates and static files, made-up data, same security policy."""
import json, re, threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from types import SimpleNamespace

import jinja2

ROOT = Path(__file__).resolve().parents[2]
POLICY = "default-src 'self'; script-src 'self'; connect-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'"


def as_jinja(source):
    """The few bits of Askama our templates use that Jinja writes differently."""
    source = re.sub(r"{% if let Some\((\w+)\) = ([\w.]+) %}", r"{% if \2 %}{% set \1 = \2 %}", source)
    return re.sub(r"([\w.]+)\.is_none\(\)", r"not \1", source).replace(".is_some()", "")


def to_json(value):
    """Same escaping as Askama's json filter, so data cannot close the script element."""
    text = json.dumps(value)
    for c in "&<>'":
        text = text.replace(c, f"\\u{ord(c):04x}")
    return text


class Site:
    def __init__(self):
        self.pages = {}  # path -> Askama template source
        self.files = {}  # path -> (content type, text)
        self.requests = []
        site = self

        class Handler(SimpleHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def __init__(self, *a, **k):
                super().__init__(*a, directory=str(ROOT), **k)

            def log_message(self, *a):
                pass

            def do_GET(self):
                path = self.path.split("?")[0]
                if path.startswith(("/static/", "/tests/js/")):
                    return super().do_GET()
                site.get(self, path)

            def do_POST(self):
                size = int(self.headers.get("content-length") or 0)
                site.post(self, self.path.split("?")[0], json.loads(self.rfile.read(size) or b"{}"))

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http.daemon_threads = True
        self.origin = f"http://127.0.0.1:{self.http.server_port}"
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def close(self):
        self.http.shutdown()
        self.http.server_close()

    def reply(self, handler, text, kind="text/html; charset=utf-8", status=200, headers=()):
        body = text.encode()
        handler.send_response(status)
        for k, v in [("Content-Type", kind), ("Content-Length", str(len(body))), ("Content-Security-Policy", POLICY), ("Cache-Control", "no-store"), *headers]:
            handler.send_header(k, v)
        handler.end_headers()
        handler.wfile.write(body)

    def render(self, source, **context):
        env = jinja2.Environment(autoescape=True, loader=jinja2.FunctionLoader(lambda name: as_jinja((ROOT / "templates" / name).read_text())))
        env.filters["json"] = to_json
        page = SimpleNamespace(theme="auto", active="voyage", user=SimpleNamespace(name="Asha"), stats_origin=None)
        return env.from_string(as_jinja(source)).render(**{"page": page, "title": "WhalePrep", **context})

    def get(self, handler, path):
        if path in self.files:
            kind, text = self.files[path]
            return self.reply(handler, text, kind)
        if path in self.pages:
            return self.reply(handler, self.render(self.pages[path]))
        self.reply(handler, "Not found", status=404)

    def post(self, handler, path, body):
        self.reply(handler, "{}", "application/json", 404)
