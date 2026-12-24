"""The real binary behind the paper tests. Same surface as mock_papers.PaperSite, as far as the tests use it."""
import json
from types import SimpleNamespace as Row
from urllib.parse import parse_qs

from mock_learn import OPTIONS, SOLUTION, STEMS
from real import RULES, RealSite


class RealPaperSite(RealSite):
    def __init__(self):
        self.posts, self.pages = [], []
        super().__init__()

    def fill(self, bank):
        # B or 2.48 is right, one question of the 2025 paper is not marked, and a 2024 paper has questions missing.
        for n, (qid, kind) in enumerate(bank.execute("SELECT id, kind FROM questions WHERE id<20001 ORDER BY id").fetchall()):
            bank.execute("UPDATE questions SET stem=?, options=?, answer=?, solution=?, year=? WHERE id=?",
                         (STEMS[n % 3], json.dumps(OPTIONS if kind == "MCQ" else []), "B" if kind == "MCQ" else "2.48", SOLUTION, 2024 + n % 2, qid))
        bank.execute("UPDATE questions SET answer=NULL WHERE id=125")
        bank.execute("INSERT INTO papers(id,title,date,shift,year,minutes,expected,rules,published) SELECT 2,'JEE Main 2024 (Online) 31st January Evening Shift','2024-01-31',2,2024,180,90,rules,1 FROM papers WHERE id=1")
        bank.execute("UPDATE questions SET paper_id=2, paper_ord=id WHERE topic_id IN (2,4,6)")

    # Who is who
    def join(self, page, name):
        context = page.context
        assert context.request.post(self.origin + "/test-login", data={"name": name}, headers={"origin": self.origin}).ok
        assert context.request.post(self.origin + "/welcome", form={"unit": "1"}, headers={"origin": self.origin}).ok
        self.pages.append(page)
        page.on("request", self.note)
        return next(c["value"] for c in context.cookies() if c["name"] == "wp")

    def leave(self, person):
        person.page.context.clear_cookies()

    def note(self, request):
        if request.method == "POST":
            body = request.post_data or ""
            self.posts.append((request.url.removeprefix(self.origin), json.loads(body) if body.startswith("{") else parse_qs(body)))

    def _fail(self, status):
        for page in self.pages:
            page.route("**/api/**", lambda r: r.fulfill(status=status, json={"error": "Something went wrong"}))
    fail = property(fset=_fail)

    # What is stored
    @property
    def papers(self):
        rows = self.db.execute("SELECT p.id, p.minutes, p.share, count(*) FROM papers p JOIN paper_questions q ON q.paper_id=p.id GROUP BY p.id ORDER BY p.created_at, p.rowid").fetchall()
        return {i: Row(id=i, minutes=m, share=s, questions=n) for i, m, s, n in rows}

    @property
    def attempts(self): return dict(self.db.execute("SELECT id, paper_id FROM attempts").fetchall())
    @property
    def deleted(self): return [] if self.one("SELECT count(*) FROM users") else ["Asha"]
    @property
    def goal(self): return self.one("SELECT goal_days FROM users")
    @property
    def theme(self): return self.one("SELECT theme FROM users")

    def finished(self, person):
        send = lambda path, **body: person.page.context.request.post(self.origin + path, headers={"origin": self.origin}, max_redirects=0, **body)
        attempt = send("/papers/real/1").headers["location"].split("/")[-1]
        assert send(f"/api/attempts/{attempt}/submit", data={"items": []}).ok
        return attempt

    def bank(self): return [{"id": i} for i in range(1, 151)]

    def add_paper(self, title, minutes, questions):
        self.db.execute("INSERT INTO papers(id,title,minutes,rules,share,created_at) VALUES('paper1',?,?,?,'share1',0)", (title, minutes, json.dumps(RULES)))
        for n, q in enumerate(questions):
            self.db.execute("INSERT INTO paper_questions(paper_id,qid,ord) VALUES('paper1',?,?)", (q["id"], n))
