"""The exam endpoints from plan Task 5, enough of them to drive the exam screen before the real server exists."""
import json
import time

from mock import ROOT, Site

ATTEMPT = "a1"
MINUTES = 180

STEMS = [
    "<p>The energy of one photon of light with wavelength 500 nm is closest to (hc = 1240 eV nm):</p>",
    r"<p>A microscope is focused on an object at the bottom of a bucket. If liquid with refractive index \(\frac{5}{3}\) is poured inside the bucket, the microscope has to be raised by 30 cm to focus the object again. The height of the liquid in the bucket is:</p>",
    '<p>Two squares are chosen at random on a chessboard (see figure). The probability that they have a side in common is:</p><p><img src="/static/qimg/test-stem.webp"></p>',
    r"<p>If $$\int_0^1 \frac{x^4(1-x)^4}{1+x^2}\,dx = \frac{22}{7} - k$$ then \(k\) is:</p>",
    r"<p>The value of \(1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16+17+18+19+20+21+22+23+24+25\) is:</p>",
]


def questions():
    options = [
        ["1.24 eV", "2.48 eV", "4.96 eV", "6.20 eV"],
        [r"\(\frac{a}{b}\)", r"\(\sqrt{2}\)", r"\(\pi\)", r"\(\frac{1}{4\pi\epsilon_0}\frac{q_1q_2}{r^2}\)"],
        ['<img src="/static/qimg/test-option.webp">', "Both statements are correct, and the second is the right explanation of the first", "Neither", "Only the first"],
    ]
    out = []
    for s, subject in enumerate(["Physics", "Chemistry", "Maths"]):
        for n in range(25):
            i = s * 25 + n
            kind = "num" if n >= 20 else "mcq"
            out.append({"id": 100 + i, "subject": subject, "kind": kind, "scored": i != 24, "stem": STEMS[i % 5], "options": options[i % 3] if kind == "mcq" else []})
    return out


class ExamSite(Site):
    def __init__(self):
        super().__init__()
        self.offset = 0
        self.questions = questions()
        self.rows = {str(q["id"]): {"value": "", "marked": False, "ms": 0, "seq": 0} for q in self.questions}
        self.deadline = self.now() + MINUTES * 60_000
        self.num_max = 5
        self.signed_in = True
        self.submitted = False
        self.posts = []
        self.attempt = ATTEMPT

    def enter(self, context): pass
    def sign_in(self): self.signed_in = True
    def sign_out(self): self.signed_in = False
    def limit_numbers(self, n): self.num_max = n
    def put(self, number, value, seq): self.rows[str(self.questions[number - 1]["id"])].update(value=value, seq=seq)
    def value(self, number): return self.rows[str(self.questions[number - 1]["id"])]["value"]
    def answered(self): return sum(r["value"] != "" for r in self.rows.values())

    def now(self):
        return int(time.time() * 1000) + self.offset

    def advance(self, ms):
        self.offset += ms
        if self.now() > self.deadline + 30_000:
            self.submitted = True

    def get(self, handler, path):
        if path == f"/exam/{ATTEMPT}":
            if not self.signed_in:
                return self.reply(handler, "", status=303, headers=[("Location", f"/sign-in?next={path}")])
            if self.submitted:
                return self.reply(handler, "", status=303, headers=[("Location", f"/result/{ATTEMPT}")])
            data = {"attempt": ATTEMPT, "now": self.now(), "deadline_at": self.deadline, "num_max": self.num_max, "questions": self.questions, "answers": self.rows}
            return self.reply(handler, self.render((ROOT / "templates/exam.html").read_text(), title="JEE Main, 7 April 2025, evening shift", data=data, maths=True))
        if path == "/sign-in":
            self.signed_in = True
            return self.reply(handler, "<title>Sign in</title>")
        if path.startswith("/result/"):
            return self.reply(handler, "<title>Your result</title><h1>Your result</h1>")
        super().get(handler, path)

    def post(self, handler, path, body):
        def say(status, value):
            self.reply(handler, json.dumps(value), "application/json", status)
        action = path.removeprefix(f"/api/attempts/{ATTEMPT}/")
        if action not in ("answers", "submit"):
            return super().post(handler, path, body)
        self.posts.append((action, body["items"]))
        result = {"result_url": f"/result/{ATTEMPT}"}
        if not self.signed_in:
            return say(401, {"error": "Sign in first", "code": "signed_out"})
        if self.submitted or self.now() > self.deadline + 30_000:
            self.submitted = True
            return say(409, {"code": "closed", **result})
        for i in body["items"]:
            row = self.rows[str(i["qid"])]
            if i["seq"] > row["seq"]:
                row.update(value=i["value"], marked=i["marked"], ms=max(row["ms"], i["ms"]), seq=i["seq"])
        if action == "submit":
            self.submitted = True
            return say(200, result)
        say(200, {"saved": [{"qid": i["qid"], "seq": self.rows[str(i["qid"])]["seq"]} for i in body["items"]], "now": self.now(), "deadline_at": self.deadline, **({} if body["items"] else {"answers": [{"qid": int(q), **r} for q, r in self.rows.items() if r["seq"] > 0]})})
