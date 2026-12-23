"""Voyage, practice and mistakes as plan Task 7 describes them, for one made-up student."""
import json
from types import SimpleNamespace as Row

from mock import Site

# As in tests/common/bank.sql: a very long word and a very long name.
NAMES = {4: "Chemical Thermodynamics", 6: "Binomial Theorem and Its Simple Applications"}
STAGES = ["Not started", "Sandbar", "Greenery", "Hills", "Lighthouse lit"]
STEMS = [
    "<p>The energy of one photon of light with wavelength 500 nm is closest to (hc = 1240 eV nm):</p>",
    r"<p>If liquid with refractive index \(\frac{5}{3}\) is poured into a bucket, a microscope focused on the bottom has to be raised by 30 cm. The height of the liquid is:</p>",
    '<p>The figure shows a ray in a prism. The angle of deviation is:</p><p><img src="/static/qimg/test-stem.webp"></p>',
]
OPTIONS = ["1.24 eV", "2.48 eV", "4.96 eV", r"\(\frac{1}{4\pi\epsilon_0}\) eV"]
SOLUTION = r"<p>FIXTURE-SOLUTION The energy is $$E=\frac{hc}{\lambda}=\frac{1240}{500}=2.48\text{ eV}$$ so the second answer is right.</p>"


def stage(tries):
    recent = tries[-20:]
    if not recent:
        return 0
    share = 100 * sum(recent) / len(recent)
    return 1 if share < 40 else 2 if share < 55 else 3 if share < 70 or len(recent) < 10 else 4


class LearnSite(Site):
    def __init__(self, new=False, names=None):
        super().__init__()
        self.units, n = [], 0
        for subject, count in [("Physics", 2), ("Chemistry", 2), ("Maths", 2)]:
            for name in (names[subject] if names else [NAMES.get(n + i + 1, f"Unit {n + i + 1}") for i in range(count)]):
                n += 1
                self.units.append(Row(unit_id=n, subject=subject, name=name, grade=11 if n % 2 else 12))
        self.tries = {u.unit_id: [] for u in self.units}
        self.member, self.signed_in, self.sign_in_ready = True, True, True
        self.chosen = [] if new else [1]
        self.current = None
        self.due, self.later, self.sessions, self.reasons, self.posts = [], [], {}, {}, []
        self.fail = None
        self.back_when_right = None
        self.week_done = 0 if new else 3

    # What the pages are given
    def island(self, u):
        t = self.tries[u.unit_id][-20:]
        return {"unit_id": u.unit_id, "name": u.name, "subject": u.subject, "stage": stage(t), "accuracy": round(100 * sum(t) / len(t)) if t else None, "tries": len(self.tries[u.unit_id])}

    def next(self):
        u = self.units[(self.chosen or [1])[0] - 1]
        return {"unit_id": u.unit_id, "unit": u.name, "reason": "You chose this chapter when you signed up."}

    def question(self, n, unit):
        kind = "num" if n == 9 else "mcq"
        return {"id": 1000 + n, "subject": unit.subject, "unit": unit.name, "kind": kind, "stem": STEMS[n % 3], "options": OPTIONS if kind == "mcq" else []}

    def home(self, handler):
        if not self.signed_in:
            sample = {**self.question(0, self.units[0]), "answer": "B", "solution": SOLUTION}
            return self.show(handler, "landing.html", member=False, active="", sample=sample, sample_from="COUNT-SAMPLE-PAPER", questions="COUNT-QUESTIONS", papers="COUNT-PAPERS", years="FIRST-YEAR to LAST-YEAR")
        if not self.chosen:
            return self.welcome(handler)
        self.show(handler, "voyage.html", data={"islands": [self.island(u) for u in self.units], "next": self.next(), "current": self.current}, next=Row(**self.next()),
                  week=Row(done=self.week_done, goal=5, days=[i < self.week_done for i in range(5)]), due=len(self.due), paper=Row(title="7 April 2025, evening shift"))

    def welcome(self, handler, problem=None, status=200, picked=""):
        self.show(handler, "welcome.html", status, **{"class": picked}, subjects=self.groups(), problem=problem)

    def groups(self):
        out = []
        for subject in ["Physics", "Chemistry", "Maths"]:
            rows = [Row(**{**self.island(u), "grade": u.grade, "stage_name": STAGES[self.island(u)["stage"]]}) for u in self.units if u.subject == subject]
            out.append(Row(name=subject, units=rows))
        return out

    def get(self, handler, path):
        if path == "/":
            return self.home(handler)
        if path == "/sign-in":
            google = Row(client_id="test", full_page="https://accounts.google.com/o/oauth2/v2/auth") if self.sign_in_ready else None
            return self.show(handler, "sign_in.html", member=False, active="", problem=None, next="/", google=google)
        if path == "/practice":
            return self.show(handler, "practice_start.html", active="practice", subjects=self.groups(), next=Row(**self.next()), due=len(self.due))
        if path == "/mistakes":
            return self.show(handler, "mistakes.html", active="mistakes", due=len(self.due), waiting=sum(n for _, n in self.later), later=[Row(when=w, count=n) for w, n in self.later])
        if path.startswith("/practice/") and (s := self.sessions.get(path.split("/")[2])):
            data = {"id": s["id"], "unit_id": s["unit"], "stage_before": s["stage_before"], "stage": stage(self.tries[s["unit"]]) if s["unit"] else None, "questions": s["questions"], "answers": s["answers"]}
            return self.show(handler, "practice.html", active="practice", title=s["title"], data=data)
        super().get(handler, path)

    def begin(self, unit=None):
        sid = f"p{len(self.sessions) + 1}"
        u = self.units[(unit or 1) - 1]
        count = 10 if unit else min(10, len(self.due))
        self.sessions[sid] = {"id": sid, "unit": unit, "title": u.name if unit else "Mistakes", "stage_before": stage(self.tries[unit]) if unit else None, "questions": [self.question(n, u) for n in range(count)], "answers": {}}
        return sid

    def post(self, handler, path, body):
        self.posts.append((path, body))
        def say(status, value):
            self.reply(handler, json.dumps(value), "application/json", status)
        if path == "/welcome" and "skip" in body:
            self.chosen = [1]
            return self.go(handler, "/")
        if path == "/welcome":
            if not 1 <= len(body.get("unit", [])) <= 3:
                return self.welcome(handler, "Pick one to three chapters.", 422, body.get("class", [""])[0])
            self.chosen = [int(u) for u in body["unit"]]
            return self.go(handler, "/")
        if path == "/practice":
            return self.go(handler, "/practice/" + self.begin(int(body["unit"][0]) if "unit" in body else None))
        if self.fail:
            return say(self.fail, {"error": "Something went wrong"})
        parts = path.split("/")
        if path.startswith("/api/practice/"):
            s = self.sessions[parts[3]]
            q = next(q for q in s["questions"] if q["id"] == body["qid"])
            if str(q["id"]) in s["answers"]:
                return say(409, {"error": "Already answered", "code": "answered"})
            key = "B" if q["kind"] == "mcq" else "2.48"
            right = body["value"] == key
            back = self.back_when_right if right else "tomorrow"
            self.tries[s["unit"] or 1].append(right)
            self.current = s["unit"] or 1
            if not right:
                self.later = [("tomorrow", 1 + sum(n for _, n in self.later))]
            reply = {"try_id": 500 + len(self.posts), "right": right, "answer": key, "solution_html": SOLUTION, "back_on": back, "stage": stage(self.tries[s["unit"]]) if s["unit"] else None}
            s["answers"][str(q["id"])] = {**reply, "value": body["value"], "reason": None}
            return say(200, reply)
        if path.startswith("/api/tries/"):
            self.reasons[int(parts[3])] = body["reason"]
            return say(200, {})
        super().post(handler, path, body)
