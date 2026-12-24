# Practice without an account

Status: practice, map and mistakes are live. Papers stay for students who sign in: the owner decided that on 24 December.

Anyone can practise without signing in. Their progress stays in their browser. The server gives out questions and marks answers, and stores nothing about the student: no cookie, no row, no log line, no page counting on these pages.

## Pages
- `/` for a visitor: beside "Sign in to start", a second button "Practise without an account" to `/guest`. The sign-in page has the same link.
- `/guest`: the map, next stop, week counter and mistakes row, looking like the member's home. Below them, one line: "Your progress is kept on this device only. Clearing the browser deletes it." with a link to "Delete my progress" (asks once) and "Sign in to use it on every device". Signing in does not carry this progress over, and the page must say so before the student signs in.
- `/guest/practice`: a chapter list to start from, and with `?unit=ID` or `?retry` a session of up to 10 questions.
- Tabs for a guest: Voyage, Practice, Papers, Sign in. Papers explains that papers need an account for now.
- A signed-in student who opens `/guest` goes to `/`.
- No first-visit form. Next stop starts with the first chapter of the list.

## Server, all without a session and `no-store`
- `GET /api/guest/units/{id}`: ids of the unit's practice questions (`in_syllabus=1`, has an answer). 404 for an unknown unit.
- `GET /api/guest/questions?ids=1,2`: at most 10, each as `Asked`. Never the answer or the solution.
- `POST /api/guest/mark` `{qid, value}`: the same checks and marks as `practice::answer`; replies `{right, answer, solution_html, marks, unit_id}` and writes nothing.
Share the marking rule with `practice::answer` instead of copying it.

## Device
`static/js/guest-store.js`, pure functions with the time passed in, tested in Node. One localStorage key `whaleprep-guest`: `{v:1, tries:[[qid,unit,right,marks,at,session]], retries:{qid:[streak,due,last]}, open:{id,unit,qids,answers}|null, goal:5}`. Keep the latest 5,000 tries.
It copies these rules from `src/progress.rs` and `src/time.rs` exactly: stage by the latest 20 tries, order of the next stop including the "same unit twice" rule, mistakes due the next day and again three days later, study days from Monday in Indian time, and the wording of the reasons.
Corrupt or full storage: practice still works, with the notice "This browser is not keeping your progress."
Two tabs: read the store again before each write.
A question answered in a session stays answered after a reload. An answer that could not reach the server can be sent again and is counted once.

## Tests
- Node: each rule above, with the same cases as the tests in `src/progress.rs`.
- Rust: the three calls; nothing is written to any table; no `set-cookie`; answers never appear in `/api/guest/questions`.
- Browser: from the front page to a finished session, the island grown, a mistake back the next day (set the clock with Playwright), reload in the middle, storage blocked, delete progress, 390 and 1440 px in both themes, keyboard, no sideways scroll.
