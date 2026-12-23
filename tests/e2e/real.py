"""The real binary with a temporary database and the fixture bank, for WHALEPREP_BIN=path/to/whaleprep."""
import json
import os
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

from mock import ROOT
from mock_exam import STEMS

BINARY = os.environ.get("WHALEPREP_BIN")
RULES = {"right": 4, "wrong": -1, "num_wrong": -1, "num_max": 5}


class RealSite:
    real_bank = False  # True uses the whole question bank, from WHALEPREP_REAL_BANK

    def __init__(self):
        self.dir = tempfile.TemporaryDirectory(prefix="whaleprep e2e ")
        folder = Path(self.dir.name)
        self.bank_file = Path(os.environ["WHALEPREP_REAL_BANK"]) if self.real_bank else folder / "bank.db"
        if not self.real_bank:
            with sqlite3.connect(self.bank_file) as bank:
                bank.executescript((ROOT / "tests/common/bank.sql").read_text())
                self.fill(bank)
            bank.close()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{s.getsockname()[1]}"
        self.origin = f"http://{address}"
        self.log = open(folder / "log", "w+")
        env = {**os.environ, "WHALEPREP_ADDR": address, "WHALEPREP_DB": str(folder / "app.db"), "WHALEPREP_BANK": str(self.bank_file), "WHALEPREP_STATIC": str(ROOT / "static"), "WHALEPREP_TEST_LOGIN": "1"}
        for name in ("GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET", "WHALEPREP_ORIGIN", "WHALEPREP_STATS_ORIGIN"):
            env.pop(name, None)
        self.process = subprocess.Popen([BINARY], env=env, cwd=folder, stdout=self.log, stderr=subprocess.STDOUT)
        for _ in range(100):
            try:
                urllib.request.urlopen(self.origin + "/healthz", timeout=1)
                break
            except OSError:
                time.sleep(0.05)
        else:
            self.log.seek(0)
            raise RuntimeError("the server did not start: " + self.log.read())
        self.set_clock = None
        self.db = sqlite3.connect(folder / "app.db", isolation_level=None, timeout=10)

    def fill(self, bank):
        """Gives the fixture questions the figures and maths the screen has to cope with."""

    def close(self):
        self.db.close()
        self.process.terminate()
        self.process.wait(10)
        self.log.close()
        self.dir.cleanup()

    def post(self, path, body):
        request = urllib.request.Request(self.origin + path, json.dumps(body).encode(), {"content-type": "application/json", "origin": self.origin})
        with urllib.request.urlopen(request, timeout=5) as r:
            return json.loads(r.read() or b"null")

    def now(self):
        return self.set_clock or int(time.time() * 1000)

    def advance(self, ms):
        """The server's test clock stands still once it has been moved."""
        self.set_clock = self.post("/test-clock", {"advance": ms})["now"]

    def one(self, sql, *values):
        return self.db.execute(sql, values).fetchone()[0]


class RealExamSite(RealSite):
    """Same surface as mock_exam.ExamSite: question n of the paper is at the same place and of the same kind."""

    def fill(self, bank):
        order = [i for (i,) in bank.execute("SELECT id FROM questions WHERE paper_id=1 ORDER BY paper_ord")]
        for n, qid in enumerate(order):
            bank.execute("UPDATE questions SET stem=? WHERE id=?", (STEMS[n % 5], qid))
        # The mock's one unscored question is number 25; the fixture's are elsewhere.
        bank.execute("UPDATE questions SET answer='1.5' WHERE id IN (120,125)")
        bank.execute("UPDATE questions SET answer=NULL WHERE id=25")
        self.questions = [{"id": i} for i in order]

    def enter(self, context):
        self.context = context
        self.db.execute("INSERT INTO papers(id,title,minutes,rules,share,created_at) VALUES('paper','JEE Main, 7 April 2025, evening shift',180,?,'share',0)", (json.dumps(RULES),))
        for n, q in enumerate(self.questions):
            self.db.execute("INSERT INTO paper_questions(paper_id,qid,ord) VALUES('paper',?,?)", (q["id"], n))
        self.sign_in()
        r = context.request.post(self.origin + "/papers/paper/start", headers={"origin": self.origin}, max_redirects=0)
        assert r.status == 303, r.text()
        self.attempt = r.headers["location"].split("/")[-1]
        self.deadline = self.one("SELECT deadline_at FROM attempts WHERE id=?", self.attempt)

    def sign_in(self):
        r = self.context.request.post(self.origin + "/test-login", data={"name": "Asha"}, headers={"origin": self.origin})
        assert r.ok, r.text()

    def sign_out(self):
        self.db.execute("DELETE FROM sessions")

    def limit_numbers(self, n):
        self.db.execute("UPDATE papers SET rules=? WHERE id='paper'", (json.dumps({**RULES, "num_max": n}),))

    def put(self, number, value, seq):
        self.db.execute("UPDATE answers SET value=?, seq=? WHERE attempt_id=? AND qid=?", (value, seq, self.attempt, self.questions[number - 1]["id"]))

    def value(self, number):
        return self.one("SELECT value FROM answers WHERE attempt_id=? AND qid=?", self.attempt, self.questions[number - 1]["id"])

    def answered(self):
        return self.one("SELECT count(*) FROM answers WHERE attempt_id=? AND value<>''", self.attempt)

    @property
    def submitted(self):
        return self.one("SELECT submitted_at IS NOT NULL FROM attempts WHERE id=?", self.attempt) == 1
