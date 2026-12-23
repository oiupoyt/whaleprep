# WhalePrep

Practice for JEE Main with real past questions, free, at <https://whaleprep.oiupoyt.space>.

- **Practice** by chapter. Each answer is marked at once, with the worked solution.
- **Mistakes** come back the next day, and once more three days after you get them right.
- **Real papers** by date and shift, marked by that year's rules, with one clock for the whole paper.
- **Your own papers** by chapter, length, difficulty and year, with a link to share.
- **A sea map** where each chapter is an island that grows as you get more right.

It is one Rust program (Axum, SQLx, Askama) with two SQLite files. `bank.db` holds the questions and is only read. `app.db` holds the students. Pages are HTML with a few small scripts and no build step.

## Run it

You need Rust, Python 3.11 or later, and `bank.db` (next section).

```sh
WHALEPREP_TEST_LOGIN=1 cargo run
```

Open <http://127.0.0.1:8080>, exactly as written. If that port is taken, set `WHALEPREP_ADDR` to another. `http://localhost:8080` shows the pages but refuses every form, because the two names count as different sites. To use the other name, set `WHALEPREP_ORIGIN=http://localhost:8080`.

Signing in needs Google (see `deploy/env.example`). Without it, use the test login: run this in the browser's console and reload.

```js
fetch('/test-login', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{"name":"Asha"}' })
```

Test login works only on your own machine. The program will not start with it on a public address.

| Setting | Default | |
|---|---|---|
| `WHALEPREP_ADDR` | `127.0.0.1:8080` | where to listen |
| `WHALEPREP_ORIGIN` | `http://` and the address above | the address students use; required if the one above is not local |
| `WHALEPREP_DB` | `app.db` | students' data, created if missing |
| `WHALEPREP_BANK` | `bank.db` | the questions |
| `WHALEPREP_STATIC` | `static` | the static files |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` | none | Google sign-in |
| `WHALEPREP_STATS_ORIGIN` | none | a GoatCounter site for page counts |
| `WHALEPREP_TEST_LOGIN` | `0` | `1` allows test login |

## Build the question bank

1. Download the [source file](https://github.com/HostServer001/jee_mains_pyqs_data_base/releases/download/v007/1762787474-DataBaseChapters-v007.pkl) (24 MB) to `~/.cache/whaleprep-source-v007.pkl`. The build checks its hash and never runs code from it.
2. Put the question figures in `static/qimg/`. They are about 200 MB and not in git, so copy them from the server or a backup. The bank uses only the ones in `static/qimg/nta/`, which come from NTA's own question papers. `tools/import/nta_figures.py` cuts them out again from the PDFs listed in `nta_figures.json`. Questions whose figure is missing are left unmarked.
3. Run `python3 tools/import/build_bank.py`. It writes `bank.db`, and lists everything it dropped or could not use in `bank.db.log.json`.

Restart the program after replacing `bank.db`. [DATA.md](DATA.md) says where the questions and answers come from and how they were checked.

## Test it

```sh
cargo test
node --test tests/js/

python3 -m venv --system-site-packages .venv && .venv/bin/pip install pytest playwright jinja2
.venv/bin/playwright install chromium
.venv/bin/pytest tools/import
WHALEPREP_BIN=target/debug/whaleprep .venv/bin/pytest tests/e2e
```

The importer's tests need the source file and the figures. Without `WHALEPREP_BIN` the browser tests use a stand-in server, which proves nothing about the real one. Before a launch, run them as `deploy/README.md` says.

## Where things are

| | |
|---|---|
| `src/` | the server: `attempts.rs` exams, `marking.rs` marks, `practice.rs` and `progress.rs` practice, `papers.rs` papers, `web/` pages |
| `templates/`, `static/` | pages, styles and scripts |
| `migrations/` | the `app.db` tables |
| `tools/import/` | builds `bank.db` |
| `deploy/` | [launch, update and rollback](deploy/README.md) |

Security notes are in [SECURITY.md](SECURITY.md).

The questions come from [jee_mains_pyqs_data_base](https://github.com/HostServer001/jee_mains_pyqs_data_base) (MIT). The fonts and KaTeX have their licences beside them in `static/`.
