use std::time::Duration;

use sqlx::{PgPool, Postgres, pool::PoolConnection};

pub const HELD: &str = "Held";

pub struct Gate {
    connection: PoolConnection<Postgres>,
}

impl Gate {
    pub async fn holding_commits_that_mention_held(pool: &PgPool) -> Self {
        let mut connection = pool.acquire().await.unwrap();
        sqlx::raw_sql(
            r#"
            CREATE FUNCTION wait_at_the_gate() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN
                IF NEW.submission::text LIKE '%"Held"%' THEN
                    PERFORM pg_advisory_xact_lock(1);
                END IF;
                RETURN NULL;
            END $$;
            CREATE CONSTRAINT TRIGGER gate AFTER INSERT ON actions
                DEFERRABLE INITIALLY DEFERRED
                FOR EACH ROW EXECUTE FUNCTION wait_at_the_gate();
            SELECT pg_advisory_lock(1);
            "#,
        )
        .execute(&mut *connection)
        .await
        .unwrap();
        Self { connection }
    }

    pub async fn wait_until_blocked(&mut self, expected: i64) -> bool {
        for _ in 0..200 {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&mut *self.connection)
            .await
            .unwrap();
            if blocked >= expected {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        false
    }

    pub async fn open(mut self) {
        sqlx::raw_sql("SELECT pg_advisory_unlock(1)")
            .execute(&mut *self.connection)
            .await
            .unwrap();
    }
}
