# Security

## Report a problem

Email kat@oiupoyt.space, or use "Report a vulnerability" on the Security tab of the GitHub repository. Please do not open a public issue.

## Signing in

- Google is the only way in. There are no passwords.
- The server checks each Google token itself: signature against Google's published keys, audience, issuer, expiry and verified email. Accounts are tied to Google's account ID, because an email address can change hands.
- The full-page sign-in uses PKCE, and a `state` value that must match a cookie in the same browser.
- A session is 32 random bytes in a cookie that scripts cannot read. Only its SHA-256 is stored. It ends after 90 days or at sign-out. On the public site its name starts with `__Host-`, so another `oiupoyt.space` site cannot plant one.

## Requests and pages

- Anything that changes data must be a request from the site's own address, checked by its `Origin` header.
- Requests are limited to 64 KB and Google tokens to 4,096 characters, so nobody can feed the server a huge or endlessly nested one.
- Each student can start 30 papers and 200 practice sessions in 24 hours, and make 120 changes a minute. An answer refused for this stays on the device and is sent again.
- Browsers are told to keep nothing except static files, so Back after signing out does not show the last student's pages.
- Templates escape text. Question HTML is cut down to a short list of tags without attributes when the bank is built, and again each time it is shown.
- The content security policy allows only the site's own scripts, plus the page counter if it is set. The sign-in page also allows Google's script, inline styles and `data:` images, which its button needs.
- A student's papers, answers and sessions give "not found" to everyone else. A shared paper shows its questions, but never who made it or how anyone did.
- Answers and solutions reach the browser only after the student has answered or finished. The sample question on the front page is the exception.

## Data

- Students' data is in one SQLite file on our server. [The privacy page](templates/privacy.html) lists what is kept.
- Deleting an account removes the student's data at once, and overwrites it in the file. Papers they made stay without a name, so shared links keep working. Backups keep older copies until they are replaced.
- Page counts, if turned on, go to our own GoatCounter. Fonts and maths are served from the site itself.

## Test login

`WHALEPREP_TEST_LOGIN=1` signs anyone in as anyone and can move the clock. The program refuses to start with it unless both its address and its public address are local, and those routes answer only when the request names a local host. Never set it on the server.

## Known advisories

From `cargo audit` on 23 December 2026:

| Advisory | Why it is accepted |
|---|---|
| RUSTSEC-2026-0459, SQLite before 3.54 can return leftover memory | It takes a prepared database and `-wal` file placed beside ours, and anyone who can do that already has our files. SQLx 0.9 does not allow the fixed version yet. Update when it does. |
| RUSTSEC-2023-0071, timing leak in `rsa` | Used only by tests, to sign made-up tokens. It is not in the program. |

It also warns that `chrono` and `basic-toml` are no longer maintained, and about a function in `tokio` that we do not call.
