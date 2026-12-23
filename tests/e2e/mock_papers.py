"""Papers, results and the account page, following the server's papers.rs and marking.rs. Several students, told apart by cookie."""
import json
import time
from http.cookies import SimpleCookie
from types import SimpleNamespace as Row

from mock_learn import OPTIONS, SOLUTION, STEMS, LearnSite

MINUTE = 60_000


class PaperSite(LearnSite):
    def __init__(self, **options):
        super().__init__(**options)
        self.sessions_now, self.papers, self.attempts = {}, {}, {}
        self.goal, self.theme, self.deleted = 5, "auto", []
        self.sign_in_ready = False  # Google's script is not wanted here
        self.real = [Row(id=1, title="JEE Main 2025 (Online) 22nd January Morning Shift", year=2025, minutes=180, expected=75, held=75, unmarked=1, day=lambda: "22 January, morning shift"),
                     Row(id=2, title="JEE Main 2024 (Online) 31st January Evening Shift", year=2024, minutes=180, expected=90, held=88, unmarked=0, day=lambda: "31 January, evening shift")]

    def now(self):
        return int(time.time() * 1000)

    def join(self, page, name):
        cookie = f"cookie-{name}"
        self.sessions_now[cookie] = name
        page.context.add_cookies([{"name": "wp", "value": cookie, "url": self.origin}])
        return cookie

    def leave(self, person):
        self.sessions_now.pop(person.cookie)

    def who(self, handler):
        cookie = SimpleCookie(handler.headers.get("cookie", "")).get("wp")
        return self.sessions_now.get(cookie.value) if cookie else None

    # Papers
    def bank(self, per_unit=25, units=None):
        out = []
        for u in self.units:
            if units and u.unit_id not in units:
                continue
            for k in range(per_unit):
                kind = "num" if k >= 20 else "mcq"
                out.append({"id": u.unit_id * 100 + k, "unit_id": u.unit_id, "unit": u.name, "subject": u.subject, "kind": kind, "stem": STEMS[k % 3], "options": OPTIONS if kind == "mcq" else [],
                            "answer": "B" if kind == "mcq" else "2.48", "difficulty": ["Easy", "Medium", "Hard"][k % 3], "year": 2024 + k % 2, "solution": SOLUTION})
        return out

    def matching(self, want):
        seen = {q for a in self.attempts.values() for q, v in a["values"].items() if v["value"]}
        return [q for q in self.bank(units=want["units"]) if (not want["difficulty"] or q["difficulty"] in want["difficulty"]) and (not want["years"] or q["year"] in want["years"]) and not (want["unseen_only"] and str(q["id"]) in seen)]

    def add_paper(self, title, minutes, questions):
        pid = f"paper{len(self.papers) + 1}"
        self.papers[pid] = Row(id=pid, share=f"share{len(self.papers) + 1}", title=title, minutes=minutes, list=questions, questions=len(questions), unmarked=sum(q["answer"] is None for q in questions))
        return self.papers[pid]

    def begin_exam(self, pid, who):
        aid = f"a{len(self.attempts) + 1}"
        self.attempts[aid] = {"id": aid, "paper": self.papers[pid], "who": who, "deadline": self.now() + self.papers[pid].minutes * MINUTE, "done": False,
                              "values": {str(q["id"]): {"value": "", "marked": False, "ms": 0, "seq": 0} for q in self.papers[pid].list}}
        return aid

    def result(self, a):
        rows, by_subject, by_unit = [], {}, {}
        for q in a["paper"].list:
            value = a["values"][str(q["id"])]["value"]
            outcome = "not_marked" if q["answer"] is None else "blank" if not value else "right" if value == q["answer"] else "wrong"
            marks = {"right": 4, "wrong": -1}.get(outcome, 0)
            rows.append({k: q[k] for k in ("id", "subject", "unit", "kind", "stem", "options", "answer", "solution")} | {"value": value, "outcome": outcome, "marks": marks})
            for table, key in ((by_subject, q["subject"]), (by_unit, q["unit"])):
                row = table.setdefault(key, Row(name=key, unit_id=q["unit_id"], right=0, wrong=0, blank=0, not_marked=0, marks=0))
                setattr(row, outcome, getattr(row, outcome) + 1)
                row.marks += marks
        lost = sorted((u for u in by_unit.values() if u.wrong), key=lambda u: -u.wrong)[:3]
        total = lambda k: sum(r["outcome"] == k for r in rows)
        return dict(title=a["paper"].title, taken_on="7 April 2025", score=sum(r["marks"] for r in rows), max_score=4 * sum(r["outcome"] != "not_marked" for r in rows), right=total("right"), wrong=total("wrong"), blank=total("blank"), not_marked=total("not_marked"),
                    actions=[Row(unit_id=u.unit_id, unit=u.name, reason=f"{u.wrong} wrong here, which cost {5 * u.wrong} marks.") for u in lost], subjects=list(by_subject.values()), chapters=list(by_unit.values()),
                    share_url=f"/s/{a['paper'].share}", data={"attempt": a["id"], "num_max": None, "questions": rows})

    def finished(self, person):
        paper = self.add_paper("JEE Main 2025 (Online) 22nd January Morning Shift", 180, self.bank())
        attempt = self.begin_exam(paper.id, person.name)
        self.attempts[attempt]["done"] = True
        return attempt

    def past(self, who):
        return [Row(attempt=a["id"], title=a["paper"].title, score=self.result(a)["score"], max_score=self.result(a)["max_score"], taken_on="7 April 2025") for a in self.attempts.values() if a["who"] == who and a["done"]]

    def get(self, handler, path):
        who = self.who(handler)
        part = path.split("/")
        if path == "/healthz":
            return self.reply(handler, "ok")
        if path.startswith("/s/"):
            paper = next((p for p in self.papers.values() if p.share == part[2]), None)
            return self.show(handler, "shared.html", active="papers", member=who is not None, paper=paper, sign_in=f"/sign-in?next={path}")
        if path in ("/privacy", "/terms"):
            return self.show(handler, path[1:] + ".html", active="", member=who is not None)
        if who is None:
            self.signed_in = False
            if path in ("/", "/sign-in"):
                return super().get(handler, path)
            return self.go(handler, f"/sign-in?next={path}")
        self.signed_in = True
        if path == "/api/me":
            return self.reply(handler, "{}", "application/json")
        if path == "/papers":
            open_now = [Row(attempt=a["id"], title=a["paper"].title) for a in self.attempts.values() if a["who"] == who and not a["done"]]
            years = [Row(year=y, papers=[p for p in self.real if p.year == y]) for y in sorted({p.year for p in self.real}, reverse=True)]
            return self.show(handler, "papers.html", active="papers", open=open_now, groups=years, past=self.past(who))
        if path == "/papers/new":
            subjects = [Row(name=s, units=[Row(id=u.unit_id, name=u.name, questions=25) for u in self.units if u.subject == s]) for s in ("Physics", "Chemistry", "Maths")]
            return self.show(handler, "builder.html", active="papers", subjects=subjects, years=[2025, 2024])
        if path == "/you":
            return self.show(handler, "you.html", active="you", name=who, email="asha@example.com", goal=self.goal, theme=self.theme)
        if path.startswith("/exam/") and part[2] in self.attempts:
            a = self.attempts[part[2]]
            if a["done"]:
                return self.go(handler, f"/result/{a['id']}")
            questions = [{"id": q["id"], "subject": q["subject"], "kind": q["kind"], "scored": q["answer"] is not None, "stem": q["stem"], "options": q["options"]} for q in a["paper"].list]
            return self.show(handler, "exam.html", title=a["paper"].title, data={"attempt": a["id"], "now": self.now(), "deadline_at": a["deadline"], "num_max": None, "questions": questions, "answers": a["values"]})
        if path.startswith("/result/") and part[2] in self.attempts:
            return self.show(handler, "result.html", active="papers", **self.result(self.attempts[part[2]]))
        super().get(handler, path)

    def post(self, handler, path, body):
        def say(status, value):
            self.reply(handler, json.dumps(value), "application/json", status)
        who, part = self.who(handler), path.split("/")
        if who is None:
            return say(401, {"error": "Sign in first"})
        if self.fail and path.startswith("/api/"):
            return say(self.fail, {"error": "Something went wrong"})
        if path == "/api/papers/count":
            self.posts.append((path, body))
            return say(200, {"available": len(self.matching(body))})
        if path == "/api/papers":
            self.posts.append((path, body))
            found = self.matching(body)
            if len(found) < body["count"]:
                return say(422, {"error": f"Only {len(found)} questions match. Ask for fewer or change your choices."})
            order = ["Physics", "Chemistry", "Maths"]
            paper = self.add_paper(f"Physics, Chemistry and Maths, {body['count']} questions", body["minutes"], sorted(found[:: max(1, len(found) // body["count"])][: body["count"]], key=lambda q: order.index(q["subject"])))
            return say(200, {"start_url": f"/papers/{paper.id}/start", "share_url": f"/s/{paper.share}"})
        if path.startswith("/papers/real/"):
            real = next(p for p in self.real if p.id == int(part[3]))
            questions = [q for q in self.bank() if q["unit_id"] % 2]
            questions[24] = {**questions[24], "answer": None}
            return self.go(handler, "/exam/" + self.begin_exam(self.add_paper(real.title, real.minutes, questions).id, who))
        if path.startswith("/papers/") and part[3:] == ["start"]:
            return self.go(handler, "/exam/" + self.begin_exam(part[2], who))
        if path.startswith("/api/attempts/"):
            a = self.attempts[part[3]]
            for i in body["items"]:
                if i["seq"] > a["values"][str(i["qid"])]["seq"]:
                    a["values"][str(i["qid"])] = {k: i[k] for k in ("value", "marked", "ms", "seq")}
            if part[4] == "submit":
                a["done"] = True
                return say(200, {"result_url": f"/result/{a['id']}"})
            return say(200, {"saved": [{"qid": i["qid"], "seq": a["values"][str(i["qid"])]["seq"]} for i in body["items"]], "now": self.now(), "deadline_at": a["deadline"]})
        if path == "/account/goal":
            self.goal = int(body["days"][0])
            return self.go(handler, "/you")
        if path == "/api/keys":
            self.letter_keys = body["on"]
            return say(200, {})
        if path == "/api/theme":
            self.theme = body["theme"]
            return say(200, {})
        if path in ("/account/delete", "/sign-out"):
            self.sessions_now = {k: v for k, v in self.sessions_now.items() if v != who}
            if path == "/account/delete":
                self.deleted.append(who)
            return self.go(handler, "/")
        super().post(handler, path, body)
