use std::collections::BTreeMap;

use serde::Serialize;
use sqlx::types::Json;

use crate::App;
use crate::bank::{Exam, Kind, Question, Track, has_maths, held, is_possible, is_right, multi_marks, rich};
use crate::error::Error;
use crate::marking::CURRENT;
use crate::progress::{in_days, next_for, record, unit_stage};
use crate::time::ist_day;

const SESSIONS_A_DAY: i64 = 200;

pub enum Source {
    Unit(i64),
    Retry,
    Next,
}

/// Starts a session of up to `count` questions and gives its id. In a unit, questions the student has
/// not tried come first, then those tried longest ago.
pub async fn begin(app: &App, user: &str, source: Source, count: usize) -> Result<String, Error> {
    let track: Track = sqlx::query_scalar("SELECT track FROM users WHERE id=?").bind(user).fetch_one(&app.db).await?;
    let unit = match source {
        Source::Unit(unit) => {
            let exam: Option<Exam> = sqlx::query_scalar("SELECT exam FROM bank.units WHERE id=?").bind(unit).fetch_optional(&app.db).await?;
            if exam.map(Exam::track) != Some(track) {
                return Err(Error::NotFound);
            }
            Some(unit)
        }
        Source::Next => Some(next_for(app, user, track.default_exam()).await?.unit_id),
        Source::Retry => None,
    };
    let qids: Vec<i64> = match unit {
        Some(unit) => sqlx::query_scalar(
            "SELECT q.id FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id
             LEFT JOIN (
               SELECT t.qid, max(t.at) AS last FROM main.tries t JOIN bank.units u ON u.id=t.unit_id
               WHERE t.user_id=?1 AND ((?4='jee' AND u.exam IN('main','advanced')) OR (?4='neet' AND u.exam='neet'))
               GROUP BY t.qid
             ) seen ON seen.qid=q.id
             WHERE t.unit_id=?2 AND q.in_syllabus=1 AND q.answer IS NOT NULL ORDER BY seen.last, random() LIMIT ?3",
        )
        .bind(user)
        .bind(unit)
        .bind(count as i64)
        .bind(track.name())
        .fetch_all(&app.db)
        .await?,
        None => sqlx::query_scalar(
            "SELECT r.qid FROM main.retries r JOIN bank.questions q ON q.id=r.qid
             JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
             WHERE r.user_id=?1 AND r.due_day<=?2 AND q.in_syllabus=1 AND q.answer IS NOT NULL
             AND ((?4='jee' AND u.exam IN('main','advanced')) OR (?4='neet' AND u.exam='neet'))
             ORDER BY r.due_day, random() LIMIT ?3",
        )
        .bind(user)
        .bind(ist_day(app.clock.now()))
        .bind(count as i64)
        .bind(track.name())
        .fetch_all(&app.db)
        .await?,
    };
    if qids.is_empty() {
        return Err(Error::NotFound);
    }

    let id = uuid::Uuid::new_v4().to_string();
    let now = app.clock.now();
    let mut tx = app.write().await?;
    let today: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM practice p WHERE p.user_id=?1 AND p.created_at>?2
         AND (
           (p.source LIKE 'unit:%' AND CAST(substr(p.source, 6) AS INTEGER) IN (
             SELECT u.id FROM bank.units u WHERE (?3='jee' AND u.exam IN('main','advanced')) OR (?3='neet' AND u.exam='neet')
           ))
           OR (p.source='retry' AND EXISTS (
             SELECT 1 FROM json_each(p.qids) j JOIN bank.questions q ON q.id=j.value
             JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
             WHERE (?3='jee' AND u.exam IN('main','advanced')) OR (?3='neet' AND u.exam='neet')
           ))
         )",
    )
    .bind(user)
    .bind(now - 24 * 3_600_000)
    .bind(track.name())
    .fetch_one(&mut *tx)
    .await?;
    if today >= SESSIONS_A_DAY {
        return Err(Error::TooMany("You have started a lot of practice today. Try again tomorrow.".into()));
    }
    sqlx::query("INSERT INTO practice(id,user_id,source,qids,created_at) VALUES(?,?,?,?,?)")
        .bind(&id)
        .bind(user)
        .bind(unit.map_or("retry".into(), |unit| format!("unit:{unit}")))
        .bind(Json(qids))
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// What the student sees after answering. `back_on` fits "is back ...".
#[derive(Serialize)]
pub struct Feedback {
    pub try_id: i64,
    pub right: bool,
    pub answer: String,
    pub solution_html: String,
    pub back_on: Option<String>,
}

/// The reply to an answer. `stage` is the unit's island now, or `None` in a retry session, which mixes units.
#[derive(Serialize)]
pub struct Marked {
    #[serde(flatten)]
    pub feedback: Feedback,
    pub stage: Option<u8>,
}

/// The unit a session practises, or `None` for a retry session.
fn unit_of(source: &str) -> Option<i64> {
    source.strip_prefix("unit:")?.parse().ok()
}

/// Checks an answer and says whether it is right and what it scores.
pub(crate) fn mark_answer(question: &Question, value: &str) -> Result<(bool, i64), Error> {
    let answer = question.answer.as_deref().ok_or(Error::NotFound)?;
    if value.is_empty() || !is_possible(question.kind, value) {
        return Err(Error::BadInput(match question.kind {
            Kind::Mcq => "Pick one of the four answers.".into(),
            Kind::Num => "Enter a number, such as 12 or 3.5.".into(),
            Kind::Multi => "Pick one or more of the four answers.".into(),
        }));
    }
    let right = is_right(question.kind, answer, value);
    let marks = match (right, question.kind) {
        (true, _) => i64::from(CURRENT.right),
        (false, Kind::Mcq) => i64::from(CURRENT.wrong),
        (false, Kind::Num) if question.is_advanced() => 0,
        (false, Kind::Num) => i64::from(CURRENT.num_wrong),
        (false, Kind::Multi) => multi_marks(answer, value),
    };
    Ok((right, marks))
}

/// Marks one answer for good.
pub async fn answer(app: &App, user: &str, practice: &str, qid: i64, value: &str, ms: i64) -> Result<Marked, Error> {
    let now = app.clock.now();
    let mut tx = app.write().await?;
    let (source, Json(qids)): (String, Json<Vec<i64>>) =
        sqlx::query_as("SELECT source, qids FROM practice WHERE id=? AND user_id=?").bind(practice).bind(user).fetch_optional(&mut *tx).await?.ok_or(Error::NotFound)?;
    if !qids.contains(&qid) {
        return Err(Error::NotFound);
    }
    let question = held(&mut *tx, &[qid]).await?.pop().ok_or(Error::NotFound)?;
    let correct = question.answer.clone().ok_or(Error::NotFound)?;
    let (right, marks) = mark_answer(&question, value)?;
    let answered: i64 = sqlx::query_scalar("SELECT count(*) FROM tries WHERE practice_id=? AND qid=?").bind(practice).bind(qid).fetch_one(&mut *tx).await?;
    if answered > 0 {
        return Err(Error::Answered);
    }
    let try_id = sqlx::query_scalar("INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at,practice_id) VALUES(?,?,?,?,?,?,?,?,?) RETURNING id")
        .bind(user)
        .bind(qid)
        .bind(question.unit_id)
        .bind(value)
        .bind(right)
        .bind(marks)
        .bind(ms.clamp(0, 3_600_000))
        .bind(now)
        .bind(practice)
        .fetch_one(&mut *tx)
        .await?;
    record(&mut tx, user, &[(qid, right)], ist_day(now)).await?;
    let due: Option<i64> = sqlx::query_scalar("SELECT due_day FROM retries WHERE user_id=? AND qid=?").bind(user).bind(qid).fetch_optional(&mut *tx).await?;
    sqlx::query("UPDATE practice SET finished_at=? WHERE id=? AND (SELECT count(*) FROM tries WHERE practice_id=practice.id)=json_array_length(qids)")
        .bind(now)
        .bind(practice)
        .execute(&mut *tx)
        .await?;
    let stage = match unit_of(&source) {
        Some(unit) => Some(unit_stage(&mut *tx, user, unit, None).await?),
        None => None,
    };
    tx.commit().await?;
    let back_on = due.map(|day| in_days(day - ist_day(now)));
    Ok(Marked { feedback: Feedback { try_id, right, answer: correct, solution_html: rich(&question.solution, &app.figures), back_on }, stage })
}

/// Notes why an answer went wrong.
pub async fn give_reason(app: &App, user: &str, try_id: i64, reason: &str) -> Result<(), Error> {
    if !["concept", "calculation", "misread", "time", "guess"].contains(&reason) {
        return Err(Error::BadInput("Pick one of the reasons.".into()));
    }
    let mut tx = app.write().await?;
    let done = sqlx::query("UPDATE tries SET reason=? WHERE id=? AND user_id=? AND NOT is_right").bind(reason).bind(try_id).bind(user).execute(&mut *tx).await?;
    tx.commit().await?;
    if done.rows_affected() == 1 { Ok(()) } else { Err(Error::NotFound) }
}

/// What the practice script starts from. Only answered questions come with an answer or a solution.
#[derive(Serialize)]
pub struct Session {
    pub id: String,
    pub unit_id: Option<i64>,
    /// The unit's island without this session's answers, and with them. `None` in a retry session.
    pub stage_before: Option<u8>,
    pub stage: Option<u8>,
    pub questions: Vec<Asked>,
    pub answers: BTreeMap<i64, Given>,
    #[serde(skip)]
    pub title: String,
    /// Whether the question it opens on has maths.
    #[serde(skip)]
    pub maths: bool,
    pub exam: Exam,
    pub map_url: String,
    /// Whether another session of the unit can start. Not for the exam the student has switched away from.
    pub again: bool,
}

#[derive(Serialize)]
pub struct Asked {
    pub id: i64,
    pub source: String,
    pub subject: String,
    pub unit: String,
    pub kind: Kind,
    pub stem: String,
    pub options: Vec<String>,
}

#[derive(Serialize)]
pub struct Given {
    pub value: String,
    pub reason: Option<String>,
    #[serde(flatten)]
    pub feedback: Feedback,
}

#[derive(sqlx::FromRow)]
struct Tried {
    id: i64,
    qid: i64,
    value: String,
    is_right: bool,
    reason: Option<String>,
    due_day: Option<i64>,
}

pub async fn session(app: &App, user: &str, id: &str) -> Result<Session, Error> {
    let (source, Json(qids)): (String, Json<Vec<i64>>) =
        sqlx::query_as("SELECT source, qids FROM practice WHERE id=? AND user_id=?").bind(id).bind(user).fetch_optional(&app.db).await?.ok_or(Error::NotFound)?;
    let unit_id = unit_of(&source);
    let (title, exam) = match unit_id {
        Some(unit) => sqlx::query_as("SELECT name, exam FROM bank.units WHERE id=?")
            .bind(unit)
            .fetch_optional(&app.db)
            .await?
            .unwrap_or_else(|| ("Practice".into(), Exam::Main)),
        None => {
            let neet: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM json_each(?1) j JOIN bank.questions q ON q.id=j.value
                 JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='neet')",
            )
            .bind(sqlx::types::Json(&qids))
            .fetch_one(&app.db)
            .await?;
            ("Mistakes".into(), if neet { Exam::Neet } else { Exam::Main })
        }
    };
    let map_url = match exam {
        Exam::Main | Exam::Neet => "/".into(),
        Exam::Advanced => "/?exam=advanced".into(),
    };
    let (stage_before, stage) = match unit_id {
        Some(unit) => (Some(unit_stage(&app.db, user, unit, Some(id)).await?), Some(unit_stage(&app.db, user, unit, None).await?)),
        None => (None, None),
    };
    let tried: Vec<Tried> = sqlx::query_as(
        "SELECT t.id, t.qid, t.value, t.is_right, t.reason, r.due_day FROM tries t
         LEFT JOIN retries r ON r.user_id=t.user_id AND r.qid=t.qid WHERE t.practice_id=?",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await?;
    let today = ist_day(app.clock.now());

    let (mut questions, mut answers) = (Vec::new(), BTreeMap::new());
    let mut maths = None;
    for question in held(&app.db, &qids).await? {
        let has_maths = has_maths(&question);
        let source = question.source();
        let Some(answer) = question.answer else { continue };
        if let Some(tried) = tried.iter().find(|tried| tried.qid == question.id) {
            let feedback = Feedback {
                try_id: tried.id,
                right: tried.is_right,
                answer,
                solution_html: rich(&question.solution, &app.figures),
                back_on: tried.due_day.map(|day| in_days(day - today)),
            };
            answers.insert(question.id, Given { value: tried.value.clone(), reason: tried.reason.clone(), feedback });
        }
        if !answers.contains_key(&question.id) {
            maths.get_or_insert(has_maths);
        }
        questions.push(Asked {
            source,
            id: question.id,
            subject: question.subject,
            unit: question.unit,
            kind: question.kind,
            stem: rich(&question.stem, &app.figures),
            options: question.options.iter().map(|option| rich(option, &app.figures)).collect(),
        });
    }
    let track: Track = sqlx::query_scalar("SELECT track FROM users WHERE id=?").bind(user).fetch_one(&app.db).await?;
    Ok(Session { id: id.into(), unit_id, stage_before, stage, questions, answers, title, maths: maths.unwrap_or(false), exam, map_url, again: unit_id.is_some() && exam.track() == track })
}
