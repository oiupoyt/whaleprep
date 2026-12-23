# Putting WhalePrep on the server

It runs on `whale-vps` as `svc-whaleprep.service`, on 127.0.0.1:8222 behind the existing Cloudflare tunnel. The tunnel needs no change.

| On the server | What |
|---|---|
| `~/services/bin/whaleprep` | the program; templates and migrations are inside it |
| `~/services/whaleprep/app.db` | students' data, created at the first start |
| `~/services/whaleprep/bank.db` | the questions, read only |
| `~/services/whaleprep/assets/` | styles, scripts, fonts and `qimg/nta/`, the question figures |
| `~/services/whaleprep/whaleprep.env` | the public address and the Google id and secret |

Commands start on the laptop, in the repo's main checkout. `whale` stands for however you reach the server with ssh.

## First launch, replacing the old site

The old site's program, database and files stay where they are, so going back is quick.

### 1. Build and check

```sh
cargo test
cargo build --release
python3 tools/import/build_bank.py
WHALEPREP_BIN=target/release/whaleprep WHALEPREP_REAL_BANK=bank.db .venv/bin/pytest tests/e2e
```

The browser tests must have both settings here. Without `WHALEPREP_BIN` they test a stand-in instead of the program, and without `WHALEPREP_REAL_BANK` the launch checks are skipped.

A build from this laptop runs on Ubuntu 24.04: it needs glibc 2.38 and the server has 2.39. Check again after changing laptops:

```sh
objdump -T target/release/whaleprep | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
```

Copy `deploy/env.example` to `whaleprep.env` and fill it in. The Google steps are in the file.

### 2. Copy everything over, without touching the old site

```sh
rsync -a --exclude=/qimg static/ whale:services/whaleprep/assets/
rsync -a static/qimg/nta/ whale:services/whaleprep/assets/qimg/nta/
rsync -a bank.db whale:services/whaleprep/bank.db
rsync -a --chmod=600 whaleprep.env whale:services/whaleprep/whaleprep.env
rsync -a target/release/whaleprep whale:services/bin/whaleprep-new
rsync -a deploy/svc-whaleprep.service whale:services/whaleprep/new.service
```

Send only `qimg/nta/`. The other pictures in `static/qimg/` on the laptop came from the old source, carry its watermark, and must not be on the public site. The old site keeps its own `static/` folder, so both can run.

### 3. Try it privately, beside the old site

```sh
ssh -L 8223:127.0.0.1:8223 whale
cd ~/services/whaleprep
WHALEPREP_ADDR=127.0.0.1:8223 WHALEPREP_STATIC=assets WHALEPREP_DB=/tmp/trial.db WHALEPREP_TEST_LOGIN=1 ../bin/whaleprep-new
```

Open <http://127.0.0.1:8223> on the laptop. To sign in without Google, run this in the browser's console and reload:

```js
fetch('/test-login', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{"name":"Trial"}' })
```

Look at the map, a practice question with a figure, and a paper. Then press Ctrl+C and run `rm /tmp/trial.db*`.

### 4. Back up and switch

On the server:

```sh
cd ~/services/whaleprep
sqlite3 whaleprep.db ".backup whaleprep-before-rebuild.db"
cp ../bin/whaleprep ../bin/whaleprep-old
cp /etc/systemd/system/svc-whaleprep.service old.service

sudo systemctl stop svc-whaleprep
mv ../bin/whaleprep-new ../bin/whaleprep
sudo install -m 644 new.service /etc/systemd/system/svc-whaleprep.service
sudo systemctl daemon-reload
sudo systemctl start svc-whaleprep
```

### 5. Check

```sh
curl -fsS http://127.0.0.1:8222/healthz                  # ok
journalctl -u svc-whaleprep -n 20 --no-pager             # "listening on ...", and no warning about Google
# Test login must not exist here: 404
curl -s -o /dev/null -w '%{http_code}\n' -X POST -H 'origin: https://whaleprep.oiupoyt.space' https://whaleprep.oiupoyt.space/test-login
```

In a browser at <https://whaleprep.oiupoyt.space>, sign in with Google using the button, sign out, and sign in again using the link under it. Then make a 5-question paper, answer it, submit it and open the result. If any of this fails, go back.

### 6. Backups, on the same day

The nightly backup still copies the old `whaleprep.db`. **Until this changes, students' data is not backed up.** In `status-website/infra/whale/`:

- `svc-backup.sh`: back up `whaleprep/app.db` as well as `whaleprep.db`. Add `whaleprep/whaleprep.env`. Keep `whaleprep/content` in the list only while that folder exists, or the backup stops.
- `svc-health.map`: use `http://127.0.0.1:8222/healthz`. It also checks the databases.
- Replace `svc-whaleprep.service` with the one here, or the next `install.sh` brings the old one back.

`static/qimg` is not in git and is not in the nightly backup. Keep a copy somewhere else. The site those figures came from may no longer serve them.

### 7. Cloudflare settings

The program itself limits each student: 30 papers and 200 practice sessions in 24 hours, and 120 changes a minute. A rate rule stops floods from people who are not signed in. In the Cloudflare dashboard for `oiupoyt.space`, under Security, add a rate limiting rule:

| Field | Value |
|---|---|
| When | URI path does not start with `/static/` |
| Count by | IP address |
| Limit | 1,000 requests in 10 seconds |
| Then | Block for 10 seconds |

- The free plan allows one rule, and only path, IP address and 10 seconds, so it cannot look at POST requests alone. The rule covers the whole domain, including the other sites on it. Check that none of them needs more.
- Do not go much lower. A whole class behind one school address may submit in the same few seconds. If a student is blocked, the exam page keeps the answers on the device and sends them again.

Under SSL/TLS, Edge Certificates, turn on HTTP Strict Transport Security (HSTS). Leave "include subdomains" off unless every site on the domain uses https.

## Going back

```sh
cd ~/services/whaleprep
sudo systemctl stop svc-whaleprep
cp ../bin/whaleprep ../bin/whaleprep-new
cp ../bin/whaleprep-old ../bin/whaleprep
sudo install -m 644 old.service /etc/systemd/system/svc-whaleprep.service
sudo systemctl daemon-reload
sudo systemctl start svc-whaleprep
```

The old site continues with its own database. Accounts and results made on the new one stay in `app.db` for the next try. If the Google client was changed for the new site, add the old redirect address to it again.

## Later updates

**The program.** Copy it to `whaleprep-new` as above, then on the server:

```sh
cd ~/services/whaleprep
sqlite3 app.db ".backup app-before-update.db"
cp ../bin/whaleprep ../bin/whaleprep-old
mv ../bin/whaleprep-new ../bin/whaleprep
sudo systemctl restart svc-whaleprep
```

Send changed files from `static/` to `assets/` before the restart, never the rest of `qimg/`. A restart takes about a second, and an open exam page keeps its answers and sends them again.

To undo an update that added a file to `migrations/`, restore the database too, because an older program refuses a newer database. This loses what students did since the update:

```sh
sudo systemctl stop svc-whaleprep
rm -f app.db-wal app.db-shm
cp app-before-update.db app.db
cp ../bin/whaleprep-old ../bin/whaleprep
sudo systemctl start svc-whaleprep
```

**The questions.** Send new figures first, then the bank under another name, then swap and restart:

```sh
rsync -a static/qimg/nta/ whale:services/whaleprep/assets/qimg/nta/
rsync -a bank.db whale:services/whaleprep/bank.new.db
ssh -t whale 'cd services/whaleprep && cp bank.db bank-before.db && mv bank.new.db bank.db && sudo systemctl restart svc-whaleprep'
```

The restart is needed: until then the program keeps using the old file. Papers already open can still be finished, and past results keep their marks. To go back, `mv bank-before.db bank.db` and restart. Commit `tools/import/ids.json` whenever a build changes it, because students' answers refer to those ids.

**The Google id, secret or address.** Edit `whaleprep.env` and restart.

## Docker

`deploy/Dockerfile` is an alternative that the server does not use. Its first lines say how to build and run it.
