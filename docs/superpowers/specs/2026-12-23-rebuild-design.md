# WhalePrep rebuild: design

Status: waiting for approval. Kept local for now: the repo is public and the current site, with email-only sign-in, is reachable.

## Goal

A JEE Main student opens WhalePrep, knows what to do next, practises real questions, sits real past papers under a clock they can trust, and sees their weak chapters improve.

## Decided with the owner

- Rebuild every screen, the exam flow and sign-in. Keep Rust, Axum, SQLite, the question bank and the marking rules.
- Sign in with Google or a phone number; either one opens an account and the other can be linked later.
- No paid services. The owner has servers but no budget.
- Existing accounts, papers and results are not carried over.
- Previous-year papers are built from the original source.
- A lively whale and ocean look, no purple, a distinctive font, buttons without rounded corners, and separate layouts for phone and monitor.
- antislop runs as an audit after the build.

Assumption to confirm: "no corners" on buttons means square, not fully round.

## Facts from the source data

Measured from release v007 of HostServer001/jee_mains_pyqs_data_base (14,973 questions).

| Fact | Value |
|---|---|
| Papers named by date and shift, 70+ questions, 2019 to 2025 | 144 |
| Single-answer MCQs with a valid key | 11,680 |
| Numerical questions | 3,263 |
| Numerical questions with an answer field | 0 (the value is missing; every one has a worked solution) |
| Questions flagged out of syllabus | 2,358 |
| Questions in nine catch-all chapters of the current bank | 1,800 |

A pattern match finds a candidate answer in 2,381 numerical solutions, but where two patterns could be compared only 31 of 34 agreed. That is not good enough to mark students with.

## Product

Voyage, Practice, Papers, You. On a monitor, Mistakes also has its own entry.

**Voyage (home).** The sea map with one recommended session with the reason for it, then mistakes due for retry, then the next full paper. New students choose their class and three chapters they have studied, and get a first session from those.

**Practice.** Ten questions by default from a chapter, a weak area or the retry list. Each answer is marked at once with the worked solution. No clock unless the student turns it on.

**Mistakes.** Every wrong answer joins a retry list: next day, then after 3, 7 and 21 days. Two correct answers in a row, on different days, clear it. The student can note why it went wrong in one tap.

**The map.** One sea per subject, one island per official unit. Islands grow with recent accuracy: a shape under the water (not started), a sandbar (under 40%), greenery (40% and up), hills (55% and up), and a lit lighthouse (70% and up over at least 10 recent questions). The same data is available as a plain list, which is also what screen readers get.

**Papers.** Two choices: a real paper by date and shift, or a custom paper by chapter, count, duration, difficulty and year. The builder shows how many questions match before the paper starts. Custom papers are different every time.

**Exam.** Question, options, clock, palette and nothing decorative. One clock for the whole paper, as in the real exam; the per-subject clocks go.

**Results.** Score, then the three most useful things to do about it, then the full breakdown and every solution.

**Sharing.** A friend can open a shared paper, sign in and take it. Answers and scores are never shared.

**Motivation.** A weekly goal the student sets (for example 5 days). Missing a day costs nothing and resets nothing. No leaderboards, fake urgency or guilt messages.

Not in this version: leaderboards, AI chat, payments, native apps, teacher accounts, NEET or JEE Advanced.

## Look

Direction: an ocean voyage with the WhalePrep whale. Mockup: `direction-mockup.html`.

| Token | Value | Use |
|---|---|---|
| Abyss | #06283D | text, navigation, exam header |
| Deep | #0B5388 | secondary filled buttons, answered questions |
| Lagoon | #A5E3E2 to #2490B0 | the sea, on the map only |
| Shallows | #BDECEB | selection, dividers |
| Foam | #F1FAFA | quiet backgrounds |
| Sand | #F7E2AC | islands, worked solutions |
| Lighthouse | #FFC93C | the one next action, progress, marked questions |
| Palm / coral | #1D7A50 / #B23A22 | right and wrong, always with a word or icon |

- Colours come from the logo's blues and teals plus sand and lighthouse yellow. No purple.
- Headings in Jost, an open font in the Futura tradition. Reading text in Source Sans 3. Maths in KaTeX. All self-hosted.
- Buttons, inputs and panels are square.
- Islands are drawn in code from chapter data: foam, beach, grass, hills, palms and a lighthouse, each with its own outline. The whale is the existing logo and marks where the student is.
- Phone: map on top, next step below, tabs at the bottom, exam buttons within thumb reach. Monitor: side navigation, the whole sea, details beside it; the exam keeps the question map in view and works from the keyboard. Tablets use the phone layout in portrait and the monitor layout in landscape.
- Motion only answers an action: an island growing after a session, the whale swimming to the next stop, a lighthouse switching on. Off when the device asks for reduced motion.
- Light and dark themes, both complete, with a toggle. Dark is the same sea at night.
- The exam screen has no map, islands or motion.

Dials: ENERGY 3, RHYTHM 2, MOTION 2. The exam screen is 1, 1, 1.

## Sign-in

Both methods cost nothing. Neither needs Firebase or a text-message provider.

**Google.** Keep the existing Google Identity code and its server-side token checks. It needs a free OAuth client ID from the owner.

**Phone, through WhatsApp.** The student taps "Continue with WhatsApp", which opens a ready-written message to WhalePrep's number. They send it. The server learns the sender's number from Meta's signed webhook and replies with a 6-digit code, which the student types into the browser they started in. The code works once, only in that browser, for 5 minutes and 5 tries.

- Cost: messages from students are free, and each business number gets 1,000 free replies a month. With no payment method on file, Meta stops delivering replies at the limit and cannot charge (Meta pricing page, checked 23 Dec 2026). One reply per sign-in gives about 1,000 phone sign-ins a month. Sessions last 90 days to save replies.
- When the limit is reached the page says so and offers Google.
- Needs a Meta developer account and a phone number the owner can give to it.
- Check before building: that Meta allows a sign-in code in an ordinary reply, and what an unverified account may do. If it does not, launch with Google only and bring the choice back to the owner.
- Not chosen: sending texts from a phone or tablet with a SIM. Personal SIMs have daily limits and bulk codes risk the number being blocked.

The server sets its own HttpOnly, Secure session cookie after either method. No other route creates a session. Sign-out deletes the session on the server. The return address after sign-in must be a path on this site. The email-only form is removed.

Phone numbers are personal data and many students are under 18. The privacy page must say what is stored and why, students can delete their account themselves, and Indian rules on children's data need checking before launch.

## Exam rules

1. The server sets the deadline when the attempt starts. Reloading, closing the tab or changing the device clock does not change it.
2. Each answer is stored on the device first, then sent with a rising sequence number. The server ignores older numbers, so a slow request cannot overwrite a newer answer.
3. The screen says "Saved" only after the server confirms. Otherwise it says the answer is on this device and retries.
4. Submitting sends every answer and waits for confirmation.
5. At the deadline the paper submits itself with no question asked. Answers that arrive up to 30 seconds late are accepted to cover slow networks. The server closes abandoned attempts itself.
6. A submitted attempt cannot be changed.
7. Marking rules are stored per paper, because the number of numericals, the "attempt any five" rule and negative marking changed between years. Each year's rule is checked against the official NTA notice before its papers go live.

## Question bank

A new importer reads the original file with a loader that permits only its two known classes, since pickle files can run code. It keeps the source id, paper title, date and shift, and writes a fresh bank database.

- The nine catch-all chapters are mapped into official units. Anything unmapped fails the import.
- Out-of-syllabus questions stay in real papers and are left out of practice by default.
- Numerical answers are read from the worked solution twice, independently. Both readings must agree. A random sample of 150 agreed answers is then checked by hand, and the set ships only if at least 149 are right.
- A numerical question without a verified answer still appears in its paper, labelled "not marked", and is left out of practice and scores.
- A paper missing questions says so, for example "88 of 90 questions available".

Source risk for the owner: the repository is MIT licensed, but its own notes say the content came from a subscription site. The licence may not cover the questions, solutions and figures.

## Architecture

One Rust binary and SQLite, as now. Bank data and student data live in separate database files, so the bank can be replaced without touching students.

| Part | Job |
|---|---|
| `auth` | token checks, sessions, account deletion |
| `bank` | read-only questions, chapters, papers |
| `papers` | custom and real paper creation, share links |
| `attempts` | clock, saving, submitting, marking |
| `practice` | sessions, instant marking, retry schedule |
| `progress` | mastery, weekly goal, next step |
| `web` | routes and Askama templates, which escape text by default |
| `static/js` | small ES modules: exam store, practice, chart, builder |
| `tools/import` | the bank importer and its checks |

No front-end framework and no bundler. Fonts and KaTeX are served locally so exams do not depend on other sites.

## Errors and empty states

Every screen has loading, empty and error states that say what to do next. If the connection drops during an exam the student can keep answering. If a session expires during an exam, answers stay on the device and send after signing in again.

## Tests that must pass

Browser tests at 390, 820 and 1440 px, against the real server:

- Ask for 40 questions, get 40. Duration, difficulty, year and unseen-only all take effect.
- The same selection twice gives different papers.
- A 2024 real paper has all three subjects and matches its source paper.
- Reload mid-exam: the clock carries on.
- Reach the deadline: the paper submits with no prompt.
- Pick A then C on a slow link: C is saved. A rejected save never shows "Saved".
- Go offline, answer five questions, reconnect: all five arrive.
- Saving after submission is refused and the score does not change.
- A friend completes a shared paper.
- A forged Google token, an unsigned webhook, and a wrong, reused or expired code create no session. A code typed in a different browser fails. An old cookie fails after sign-out. An outside return address is ignored.
- No page scrolls sideways. Every control works by keyboard. Text meets WCAG AA in both themes.

## Launch

Built on the `rebuild` branch and tried on a private address first. Before replacing the current site: back up its database, get the owner's go-ahead, deploy, run the tests above against the public address, keep the old version ready to restore. The old database is kept offline for 30 days, then deleted if the owner agrees.
