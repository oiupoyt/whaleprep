use sqlx::SqliteConnection;

use crate::error::Error;

/// Updates the retry list after an answer. A mistake is due the next day; right then, it is due once
/// more three days later; right again clears it. A right answer before it is due changes nothing.
pub(crate) async fn record(tx: &mut SqliteConnection, user: &str, qid: i64, right: bool, day: i64) -> Result<(), Error> {
    if !right {
        sqlx::query(
            "INSERT INTO retries(user_id,qid,streak,due_day,last_day) VALUES(?1,?2,0,?3+1,?3)
             ON CONFLICT DO UPDATE SET streak=0, due_day=excluded.due_day, last_day=excluded.last_day",
        )
        .bind(user)
        .bind(qid)
        .bind(day)
        .execute(tx)
        .await?;
        return Ok(());
    }
    let streak: Option<i64> = sqlx::query_scalar("SELECT streak FROM retries WHERE user_id=? AND qid=? AND due_day<=?")
        .bind(user)
        .bind(qid)
        .bind(day)
        .fetch_optional(&mut *tx)
        .await?;
    let sql = match streak {
        None => return Ok(()),
        Some(0) => "UPDATE retries SET streak=1, due_day=?3+3, last_day=?3 WHERE user_id=?1 AND qid=?2",
        Some(_) => "DELETE FROM retries WHERE user_id=?1 AND qid=?2 AND due_day<=?3",
    };
    sqlx::query(sql).bind(user).bind(qid).bind(day).execute(tx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;

    use super::*;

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
            record(&mut db, "u", 1, *right, *day).await.unwrap();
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
