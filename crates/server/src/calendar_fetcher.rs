use std::{sync::Arc, time::Duration};

use jiff::Timestamp;
use sqlx::PgPool;
use tokio::{
    sync::Semaphore,
    task::JoinSet,
    time::{MissedTickBehavior, interval},
};

use crate::{
    calendar_client::{CalendarClient, Problem},
    calendar_link::CalendarKey,
    calendars::{Calendars, ToFetch},
    store::StoreError,
};

const MOST_AT_ONCE: usize = 8;

#[derive(Clone)]
pub struct CalendarFetcher {
    calendars: Calendars,
    client: CalendarClient,
}

impl CalendarFetcher {
    pub fn new(pool: PgPool, key: CalendarKey, client: CalendarClient) -> Self {
        Self {
            calendars: Calendars::new(pool, key),
            client,
        }
    }

    pub async fn run(self, every: Duration) {
        let mut ticks = interval(every);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            if let Err(error) = self.fetch_due(Timestamp::now()).await {
                tracing::error!(%error, "cannot look for calendars to fetch");
            }
        }
    }

    pub async fn fetch_due(&self, now: Timestamp) -> Result<(), StoreError> {
        let places = Arc::new(Semaphore::new(MOST_AT_ONCE));
        let mut fetching = JoinSet::new();
        for calendar in self.calendars.due_for_a_fetch(now).await? {
            let (fetcher, places) = (self.clone(), places.clone());
            fetching.spawn(async move {
                let _place = places.acquire().await;
                fetcher.fetch(calendar, now).await;
            });
        }
        while let Some(finished) = fetching.join_next().await {
            if let Err(error) = finished {
                tracing::error!(%error, "a calendar fetch stopped halfway");
            }
        }
        Ok(())
    }

    async fn fetch(&self, calendar: ToFetch, now: Timestamp) {
        let id = calendar.id.as_uuid();
        let result = match self.calendars.link_of(&calendar) {
            Ok(link) => self.client.fetch(&link).await,
            Err(_) => Err(Problem::LinkUnreadable),
        };
        if let Err(problem) = &result {
            tracing::warn!(calendar = %id, ?problem, "cannot fetch a calendar");
        }
        if let Err(error) = self.calendars.save_fetch(&calendar, result, now).await {
            tracing::error!(calendar = %id, ?error, "cannot save a calendar");
        }
    }
}
