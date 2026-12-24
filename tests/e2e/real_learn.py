"""The real binary behind the learning tests, by the server lane. Same surface as mock_learn.LearnSite, where the server allows it."""
import json
from urllib.parse import parse_qs

from mock_learn import OPTIONS, SOLUTION, STEMS
from real import RealSite


class RealLearnSite(RealSite):
    def __init__(self, new=False, **_):
        self.new, self.context, self.posts = new, None, []
        super().__init__()

    def fill(self, bank):
        # As in the mock: B or 2.48 is right, and every unit has nine MCQs and one number question.
        for n, (qid, kind) in enumerate(bank.execute("SELECT id, kind FROM questions WHERE id<20001 ORDER BY id").fetchall()):
            bank.execute("UPDATE questions SET stem=?, options=?, answer=?, solution=? WHERE id=?",
                         (STEMS[n % 3], json.dumps(OPTIONS if kind == "MCQ" else []), "B" if kind == "MCQ" else "2.48", SOLUTION, qid))
        bank.execute("UPDATE questions SET in_syllabus=0 WHERE id<20001 AND (id-1)%25 NOT IN (0,1,2,3,4,5,6,7,8,20)")

    def enter(self, page):
        self.page, self.context = page, page.context
        headers = {"origin": self.origin}
        assert self.context.request.post(self.origin + "/test-login", data={"name": "Asha"}, headers=headers).ok
        if not self.new:
            assert self.context.request.post(self.origin + "/welcome", form={"unit": "1"}, headers=headers).ok
        page.on("request", self.note)

    def note(self, request):
        if request.method != "POST": return
        path, body = request.url.removeprefix(self.origin), request.post_data or ""
        self.posts.append((path, json.loads(body) if body.startswith("{") else parse_qs(body)))

    @property
    def user(self): return self.one("SELECT id FROM users")

    def _signed_in(self, on):
        if not on:
            self.db.execute("DELETE FROM sessions"); self.context.clear_cookies()
    signed_in = property(fset=_signed_in)

    def _fail(self, status): self.page.route("**/api/**", lambda r: r.fulfill(status=status, json={"error": "Something went wrong"}))
    fail = property(fset=_fail)

    def _due(self, qids):
        today = (self.now() + 19_800_000) // 86_400_000
        for q in qids: self.db.execute("INSERT INTO retries(user_id,qid,due_day,last_day) VALUES(?,?,?,?)", (self.user, q, today, today - 1))
    due = property(fset=_due)

    def _later(self, _): pass
    later = property(fset=_later)
    sign_in_ready = property(fset=_later)

    @property
    def reasons(self): return dict(self.db.execute("SELECT id, reason FROM tries WHERE reason IS NOT NULL").fetchall())

    def begin(self, unit):
        r = self.context.request.post(self.origin + "/practice", form={"unit": str(unit)}, headers={"origin": self.origin}, max_redirects=0)
        return r.headers["location"].split("/")[-1]
