use domain::{Due, NoticeKind};
use jiff::civil::{Date, Weekday};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    En,
    Da,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Da => "da",
        }
    }

    pub fn with_code(code: &str) -> Option<Self> {
        [Self::En, Self::Da]
            .into_iter()
            .find(|language| language.code() == code)
    }

    pub fn headline(self, kind: NoticeKind, title: &str) -> String {
        match (self, kind) {
            (_, NoticeKind::OnTime) => title.to_owned(),
            (Self::En, NoticeKind::Late) => format!("Late: {title}"),
            (Self::Da, NoticeKind::Late) => format!("Forsinket: {title}"),
            (Self::En, NoticeKind::Nag) => format!("Still open: {title}"),
            (Self::Da, NoticeKind::Nag) => format!("Mangler stadig: {title}"),
        }
    }

    pub fn when_due(self, due: &Due) -> String {
        let date = self.short_date(due.date);
        let time = due.time.map(|time| time.strftime("%H:%M"));
        match (self, time) {
            (Self::En, Some(time)) => format!("Due {date} at {time}"),
            (Self::En, None) => format!("Due {date}"),
            (Self::Da, Some(time)) => format!("Frist {date} kl. {time}"),
            (Self::Da, None) => format!("Frist {date}"),
        }
    }

    fn short_date(self, date: Date) -> String {
        match self {
            Self::En => date.strftime("%a %-d %b").to_string(),
            Self::Da => {
                let weekday = danish_weekday(date.weekday());
                format!("{weekday} {}. {}", date.day(), danish_month(date))
            }
        }
    }
}

fn danish_weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "man.",
        Weekday::Tuesday => "tirs.",
        Weekday::Wednesday => "ons.",
        Weekday::Thursday => "tors.",
        Weekday::Friday => "fre.",
        Weekday::Saturday => "lør.",
        Weekday::Sunday => "søn.",
    }
}

fn danish_month(date: Date) -> &'static str {
    match date.month() {
        1 => "jan.",
        2 => "feb.",
        3 => "mar.",
        4 => "apr.",
        5 => "maj",
        6 => "jun.",
        7 => "jul.",
        8 => "aug.",
        9 => "sep.",
        10 => "okt.",
        11 => "nov.",
        _ => "dec.",
    }
}
