use std::collections::HashMap;

use serde::Serialize;
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteExecutor;
use sqlx::types::Json;

use crate::App;
use crate::bank::{Exam, Track, Unit, units_for};
use crate::error::Error;
use crate::marking::CURRENT;
use crate::time::{ist_day, ist_midnight};

/// How many of the latest tries decide an island's stage.
const RECENT: usize = 20;
/// How many tries make a study day.
const STUDY_DAY: i64 = 10;

/// How far an island has grown, from 0 (not started) to 4 (lighthouse lit), by its latest tries.
pub fn stage(recent: &[bool]) -> u8 {
    stage_of(recent.iter().filter(|right| **right).count(), recent.len())
}

fn stage_of(right: usize, tries: usize) -> u8 {
    match right * 100 {
        _ if tries == 0 => 0,
        share if share < 40 * tries => 1,
        share if share < 55 * tries => 2,
        share if share < 70 * tries || tries < 10 => 3,
        _ => 4,
    }
}

/// The stage of one unit's island, leaving out the tries of one practice session if given.
pub(crate) async fn unit_stage<'e>(db: impl SqliteExecutor<'e>, user: &str, unit: i64, without: Option<&str>) -> Result<u8, Error> {
    let recent: Vec<bool> = sqlx::query_scalar(
        "SELECT is_right FROM tries WHERE user_id=?1 AND unit_id=?2 AND (?3 IS NULL OR practice_id IS NOT ?3) ORDER BY at DESC, id DESC LIMIT ?4",
    )
    .bind(user)
    .bind(unit)
    .bind(without)
    .bind(RECENT as i64)
    .fetch_all(db)
    .await?;
    Ok(stage(&recent))
}

/// A unit on the map.
#[derive(Serialize)]
pub struct Island {
    pub unit_id: i64,
    pub name: String,
    pub subject: String,
    pub stage: u8,
    /// Percent right lately, rounded down so it never promises a stage that is not there.
    pub accuracy: Option<u8>,
    pub tries: i64,
}

/// The unit to practise next, and why.
#[derive(Serialize)]
pub struct Next {
    pub unit_id: i64,
    pub unit: String,
    pub reason: String,
}

/// Everything the map shows. `current` is the unit of the latest try.
pub struct Overview {
    pub islands: Vec<Island>,
    pub next: Next,
    pub current: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct Record {
    unit_id: i64,
    tries: i64,
    recent: i64,
    recent_right: i64,
    /// Marks missed in the recent ones, counting what was taken away.
    lost: i64,
    last_at: i64,
    last_id: i64,
}

impl Record {
    fn stage(&self) -> u8 {
        stage_of(self.recent_right as usize, self.recent as usize)
    }

    fn lit(&self) -> bool {
        self.stage() == 4
    }

    fn loss(&self) -> String {
        match self.recent {
            1 => format!("You lost {} marks on your last question here.", self.lost),
            recent => format!("You lost {} marks in your last {recent} questions here.", self.lost),
        }
    }
}

pub async fn overview(app: &App, user: &str) -> Result<Overview, Error> {
    overview_for(app, user, Exam::Main).await
}

/// Everything one exam's map shows.
pub async fn overview_for(app: &App, user: &str, exam: Exam) -> Result<Overview, Error> {
    let units = units_for(app, exam).await?;
    let records: Vec<Record> = sqlx::query_as(
        "SELECT unit_id, count(*) AS tries, sum(n<=?1) AS recent, sum(n<=?1 AND is_right) AS recent_right,
           sum(CASE WHEN n<=?1 AND NOT is_right THEN ?2-marks ELSE 0 END) AS lost, max(at) AS last_at, max(id) AS last_id
         FROM (SELECT t.*, row_number() OVER(PARTITION BY t.unit_id ORDER BY t.at DESC, t.id DESC) AS n
               FROM tries t JOIN bank.units u ON u.id=t.unit_id WHERE t.user_id=?3 AND u.exam=?4)
         GROUP BY unit_id",
    )
    .bind(RECENT as i64)
    .bind(CURRENT.right)
    .bind(user)
    .bind(exam.name())
    .fetch_all(&app.db)
    .await?;
    let records: HashMap<i64, Record> = records.into_iter().map(|record| (record.unit_id, record)).collect();

    let next = choose(app, user, &units, &records, exam.track()).await?;
    let current = units.iter().filter_map(|unit| records.get(&unit.id)).max_by_key(|record| (record.last_at, record.last_id)).map(|record| record.unit_id);
    let islands = units
        .into_iter()
        .map(|unit| {
            let record = records.get(&unit.id);
            Island {
                unit_id: unit.id,
                name: unit.name,
                subject: unit.subject,
                stage: record.map_or(0, Record::stage),
                accuracy: record.map(|record| (100 * record.recent_right / record.recent) as u8),
                tries: record.map_or(0, |record| record.tries),
            }
        })
        .collect();
    Ok(Overview { islands, next, current })
}

pub async fn islands(app: &App, user: &str) -> Result<Vec<Island>, Error> {
    Ok(overview(app, user).await?.islands)
}

pub async fn next(app: &App, user: &str) -> Result<Next, Error> {
    Ok(overview(app, user).await?.next)
}

pub async fn next_for(app: &App, user: &str, exam: Exam) -> Result<Next, Error> {
    Ok(overview_for(app, user, exam).await?.next)
}

/// Goes through the units in this order: those whose lighthouse is not lit, by marks lost in their
/// latest tries; those chosen at sign-up and not tried yet; the others not tried yet; then the rest,
/// lit ones last, by how long they have been left. The unit of the last two sessions gives way to the
/// next in line.
async fn choose(app: &App, user: &str, units: &[Unit], records: &HashMap<i64, Record>, track: Track) -> Result<Next, Error> {
    let chosen: Vec<i64> = sqlx::query_scalar(
        "SELECT s.unit_id FROM start_units s JOIN bank.units u ON u.id=s.unit_id
         WHERE s.user_id=?1 AND ((?2='jee' AND u.exam IN('main','advanced')) OR (?2='neet' AND u.exam='neet'))",
    )
    .bind(user)
    .bind(track.name())
    .fetch_all(&app.db)
    .await?;
    let class: Option<String> = sqlx::query_scalar("SELECT class FROM users WHERE id=?").bind(user).fetch_one(&app.db).await?;
    let today = ist_day(app.clock.now());

    let (mut losing, mut resting) = (Vec::new(), Vec::new());
    for unit in units {
        match records.get(&unit.id) {
            Some(record) if record.lost > 0 && !record.lit() => losing.push((unit, record)),
            Some(record) => resting.push((unit, record)),
            None => {}
        }
    }
    losing.sort_by_key(|(_, record)| -record.lost);
    resting.sort_by_key(|(_, record)| (record.lit(), record.last_at));
    let mut untried: Vec<&Unit> = units.iter().filter(|unit| !records.contains_key(&unit.id)).collect();
    let too_early = |unit: &Unit| class.as_deref() == Some("11") && unit.grade == 12;
    untried.sort_by_key(|unit| (!chosen.contains(&unit.id), too_early(unit)));

    let losing = losing.into_iter().map(|(unit, record)| (unit, record.loss()));
    let untried = untried.into_iter().map(|unit| {
        let reason = if chosen.contains(&unit.id) { "You chose this chapter when you signed up." } else { "You have not tried this chapter yet." };
        (unit, reason.to_string())
    });
    let resting = resting.into_iter().map(|(unit, record)| (unit, format!("You last practised this {}.", days_ago(today - ist_day(record.last_at)))));
    let candidates: Vec<(&Unit, String)> = losing.chain(untried).chain(resting).collect();

    let repeated = repeated_unit(app, user, track).await?;
    let (unit, reason) = candidates
        .iter()
        .find(|(unit, _)| Some(unit.id) != repeated)
        .or(candidates.first())
        .ok_or_else(|| anyhow::anyhow!("the bank has no units to practise"))?;
    Ok(Next { unit_id: unit.id, unit: unit.name.clone(), reason: reason.clone() })
}

/// The unit of the student's last two sessions, if it was the same. Retry sessions and sessions left
/// without an answer do not count.
async fn repeated_unit(app: &App, user: &str, track: Track) -> Result<Option<i64>, Error> {
    let last: Vec<String> = sqlx::query_scalar(
        "SELECT p.source FROM practice p JOIN bank.units u ON u.id=CAST(substr(p.source, 6) AS INTEGER)
         WHERE p.user_id=?1 AND p.source LIKE 'unit:%'
         AND ((?2='jee' AND u.exam IN('main','advanced')) OR (?2='neet' AND u.exam='neet'))
         AND EXISTS(SELECT 1 FROM tries t WHERE t.practice_id=p.id AND t.unit_id=u.id)
         ORDER BY p.created_at DESC, p.rowid DESC LIMIT 2",
    )
    .bind(user)
    .bind(track.name())
    .fetch_all(&app.db)
    .await?;
    Ok(match &last[..] {
        [one, two] if one == two => one.strip_prefix("unit:").and_then(|unit| unit.parse().ok()),
        _ => None,
    })
}

fn days_ago(days: i64) -> String {
    match days {
        ..=0 => "today".into(),
        1 => "yesterday".into(),
        days => format!("{days} days ago"),
    }
}

/// Study days so far this week, from Monday, and how many the student aims for.
pub async fn week(app: &App, user: &str, track: Track) -> Result<(i64, i64), Error> {
    let today = ist_day(app.clock.now());
    // Day 0 was a Thursday.
    let monday = today - (today + 3).rem_euclid(7);
    let done = sqlx::query_scalar(
        "SELECT count(*) FROM (
           SELECT 1 FROM tries t JOIN bank.units u ON u.id=t.unit_id
           WHERE t.user_id=?1 AND t.at>=?2
           AND ((?4='jee' AND u.exam IN('main','advanced')) OR (?4='neet' AND u.exam='neet'))
           GROUP BY (t.at-?2)/86400000 HAVING count(*)>=?3
         )",
    )
    .bind(user)
    .bind(ist_midnight(monday))
    .bind(STUDY_DAY)
    .bind(track.name())
    .fetch_one(&app.db)
    .await?;
    let goal = sqlx::query_scalar("SELECT goal_days FROM users WHERE id=?").bind(user).fetch_one(&app.db).await?;
    Ok((done, goal))
}

/// Mistakes by the day they are due, as (days from today, how many). Those that can no longer be
/// practised are left out.
pub async fn mistakes(app: &App, user: &str, track: Track) -> Result<Vec<(i64, i64)>, Error> {
    Ok(sqlx::query_as(
        "SELECT max(r.due_day-?2, 0) AS days, count(*) FROM retries r
         JOIN bank.questions q ON q.id=r.qid
         JOIN bank.topics t ON t.id=q.topic_id
         JOIN bank.units u ON u.id=t.unit_id
         WHERE r.user_id=?1 AND q.in_syllabus=1 AND q.answer IS NOT NULL
         AND ((?3='jee' AND u.exam IN('main','advanced')) OR (?3='neet' AND u.exam='neet'))
         GROUP BY days ORDER BY days",
    )
    .bind(user)
    .bind(ist_day(app.clock.now()))
    .bind(track.name())
    .fetch_all(&app.db)
    .await?)
}

pub async fn due(app: &App, user: &str, track: Track) -> Result<i64, Error> {
    Ok(mistakes(app, user, track).await?.first().filter(|(days, _)| *days == 0).map_or(0, |(_, count)| *count))
}

/// Words that fit "is back ...".
pub fn in_days(days: i64) -> String {
    match days {
        ..=0 => "today".into(),
        1 => "tomorrow".into(),
        days => format!("in {days} days"),
    }
}

/// Updates the retry list after answers, given as (question, right). A mistake is due the next day;
/// right then, it is due once more three days later; right again clears it. A right answer before it
/// is due changes nothing.
pub(crate) async fn record(tx: &mut SqliteConnection, user: &str, answers: &[(i64, bool)], day: i64) -> Result<(), Error> {
    let those = |right: bool| Json(answers.iter().filter(|(_, r)| *r == right).map(|(qid, _)| *qid).collect::<Vec<_>>());
    for (qids, sql) in [
        (
            those(false),
            "INSERT INTO retries(user_id,qid,streak,due_day,last_day) SELECT ?1, value, 0, ?3+1, ?3 FROM json_each(?2) WHERE true
             ON CONFLICT DO UPDATE SET streak=0, due_day=excluded.due_day, last_day=excluded.last_day",
        ),
        // Before the next one, which would make a first success look like a second.
        (those(true), "DELETE FROM retries WHERE user_id=?1 AND qid IN(SELECT value FROM json_each(?2)) AND due_day<=?3 AND streak>0"),
        (those(true), "UPDATE retries SET streak=1, due_day=?3+3, last_day=?3 WHERE user_id=?1 AND qid IN(SELECT value FROM json_each(?2)) AND due_day<=?3"),
    ] {
        sqlx::query(sql).bind(user).bind(qids).bind(day).execute(&mut *tx).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;

    use super::*;

    #[test]
    fn stages() {
        let r = |right: usize, n: usize| (0..n).map(|i| i < right).collect::<Vec<_>>();
        assert_eq!([stage(&[]), stage(&r(3, 10)), stage(&r(4, 10)), stage(&r(11, 20)), stage(&r(7, 10)), stage(&r(7, 9))], [0, 1, 2, 3, 4, 3]);
        assert_eq!([stage(&r(0, 1)), stage(&r(1, 1)), stage(&r(13, 20)), stage(&r(20, 20)), stage(&r(10, 19))], [1, 3, 3, 4, 2]);
    }

    async fn student() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&mut db).await.unwrap();
        sqlx::query("INSERT INTO users(id,name,created_at) VALUES('u','Asha',0)").execute(&mut db).await.unwrap();
        db
    }

    /// Records answers given as (day, right) and gives the retry row as (streak, due day).
    async fn after(answers: &[(i64, bool)]) -> Option<(i64, i64)> {
        let mut db = student().await;
        for (day, right) in answers {
            record(&mut db, "u", &[(1, *right)], *day).await.unwrap();
        }
        sqlx::query_as("SELECT streak, due_day FROM retries").fetch_optional(&mut db).await.unwrap()
    }

    #[tokio::test]
    async fn a_mistake_is_due_the_next_day_then_three_days_later() {
        assert_eq!(after(&[(10, false)]).await, Some((0, 11)));
        assert_eq!(after(&[(10, false), (11, true)]).await, Some((1, 14)));
        assert_eq!(after(&[(10, false), (11, true), (14, true)]).await, None);
        assert_eq!(after(&[(10, false), (20, true)]).await, Some((1, 23)), "a late retry counts");
    }

    #[tokio::test]
    async fn right_before_it_is_due_changes_nothing() {
        assert_eq!(after(&[(10, false), (10, true)]).await, Some((0, 11)));
        assert_eq!(after(&[(10, false), (11, true), (11, true)]).await, Some((1, 14)));
        assert_eq!(after(&[(10, false), (11, true), (13, true)]).await, Some((1, 14)));
    }

    #[tokio::test]
    async fn wrong_starts_over() {
        assert_eq!(after(&[(10, false), (11, true), (12, false)]).await, Some((0, 13)));
        assert_eq!(after(&[(10, false), (11, true), (11, false)]).await, Some((0, 12)));
    }

    #[tokio::test]
    async fn right_first_time_is_not_a_mistake() {
        assert_eq!(after(&[(10, true)]).await, None);
    }
}
