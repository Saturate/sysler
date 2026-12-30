#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::StatusCode;
use common::{app::App, *};
use serde_json::{Value, json};
use sqlx::PgPool;

const LIBRARY: u128 = 0x201;
const PRIVATE: u128 = 0x101;
const HOME_SET: &str = "/dav/calendars/";
const CALENDAR_NAMESPACE: &str = "urn:ietf:params:xml:ns:caldav";

const WHO_AM_I: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<A:propfind xmlns:A="DAV:"><A:prop><A:current-user-principal/><A:principal-URL/><A:resourcetype/></A:prop></A:propfind>"#;
const WHERE_ARE_MY_CALENDARS: &str = r#"<propfind xmlns="DAV:" xmlns:CAL="urn:ietf:params:xml:ns:caldav">
<prop><CAL:calendar-home-set/><displayname/></prop></propfind>"#;
const WHAT_CALENDARS: &str = r#"<propfind xmlns="DAV:" xmlns:CAL="urn:ietf:params:xml:ns:caldav" xmlns:CS="http://calendarserver.org/ns/">
<prop><resourcetype/><displayname/><current-user-privilege-set/><CAL:supported-calendar-component-set/>
<supported-report-set/><CS:getctag/><sync-token/><CS:source/></prop></propfind>"#;
const VERSIONS: &str =
    r#"<propfind xmlns="DAV:"><prop><getetag/><getcontenttype/></prop></propfind>"#;
const EVERY_EVENT: &str = r#"<C:calendar-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
<D:prop><D:getetag/><C:calendar-data/></D:prop>
<C:filter><C:comp-filter name="VCALENDAR"><C:comp-filter name="VEVENT"/></C:comp-filter></C:filter></C:calendar-query>"#;

fn calendar(project: u128) -> String {
    format!("{HOME_SET}{}/", uuid(project))
}

fn entry(project: u128, task: u128) -> String {
    format!("{}{}.ics", calendar(project), own_name(task))
}

fn own_name(task: u128) -> String {
    format!("sysler-{}", uuid(task))
}

fn changes_after(token: &str) -> String {
    format!(
        r#"<sync-collection xmlns="DAV:"><sync-token>{token}</sync-token><sync-level>1</sync-level><prop><getetag/></prop></sync-collection>"#
    )
}

fn fetch(hrefs: &[&str]) -> String {
    let hrefs: String = hrefs
        .iter()
        .map(|href| format!("<D:href>{href}</D:href>"))
        .collect();
    format!(
        r#"<C:calendar-multiget xmlns:D="DAV:" xmlns:C="{CALENDAR_NAMESPACE}"><D:prop><D:getetag/><C:calendar-data/></D:prop>{hrefs}</C:calendar-multiget>"#
    )
}

fn due(task: u128, seen: Value, date: &str, time: Option<&str>) -> Value {
    json!({
        "type": "set_due", "task": uuid(task), "applies_to": "this_occurrence",
        "due": {"seen": seen, "to": {"date": date, "time": time, "zone": "Europe/Copenhagen"}},
    })
}

async fn app_of(api: &Api, user: u128) -> App {
    show_overdue_today(api, user, false).await;
    app_with_defaults(api, user).await
}

async fn app_with_defaults(api: &Api, user: u128) -> App {
    let new = json!({"id": uuid(0x700 + user), "name": "Calendar"});
    let path = "/v1/app-passwords";
    App::of(
        &api.call(user, axum::http::Method::POST, path, Some(new))
            .await,
    )
}

async fn show_overdue_today(api: &Api, user: u128, is_shown: bool) {
    let wanted = json!({"overdue_is_shown_today": is_shown});
    let path = "/v1/app-settings";
    let put = axum::http::Method::PUT;
    let reply = api.call(user, put, path, Some(wanted.clone())).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(api.get(user, path).await.body, wanted);
}

async fn home_with_a_dated_task(pool: PgPool) -> (Api, App) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, set_due(PLANTS, "2027-01-15")).await;
    let app = app_of(&api, ALLAN).await;
    (api, app)
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_finds_the_calendars_from_the_address_alone(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let well_known = app
        .dav(&api, "PROPFIND", "/.well-known/caldav", 0, WHO_AM_I)
        .await;
    assert_eq!(well_known.status, StatusCode::MOVED_PERMANENTLY);
    assert_eq!(well_known.headers["location"], "/dav/");

    let options = app.dav(&api, "OPTIONS", "/dav/", 0, "").await;
    assert_eq!(options.status, StatusCode::OK);
    assert!(
        options.headers["dav"]
            .to_str()
            .unwrap()
            .contains("calendar-access")
    );

    let root = app.found(&api, "PROPFIND", "/dav/", 0, WHO_AM_I).await;
    let person = root.of("/dav/").text("current-user-principal");
    assert_eq!(person, format!("/dav/people/{}/", uuid(ALLAN)));
    let person_page = app
        .found(&api, "PROPFIND", &person, 0, WHERE_ARE_MY_CALENDARS)
        .await;
    assert_eq!(person_page.of(&person).text("calendar-home-set"), HOME_SET);

    let home = app
        .found(&api, "PROPFIND", HOME_SET, 1, WHAT_CALENDARS)
        .await;
    assert_eq!(home.hrefs(), [HOME_SET, &calendar(HOME)]);
    assert_eq!(home.of(HOME_SET).children("resourcetype"), ["collection"]);
    let shown = home.of(&calendar(HOME));
    assert_eq!(shown.text("displayname"), "Home");
    assert_eq!(shown.children("resourcetype"), ["collection", "calendar"]);
    assert_eq!(shown.names("supported-calendar-component-set"), ["VEVENT"]);
    assert_eq!(shown.missing(), ["source"]);
}

fn rights(found: &common::app::Found, href: &str) -> Vec<String> {
    found.of(href).grandchildren("current-user-privilege-set")
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_is_told_what_it_may_change(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = calendar(HOME);
    let task = entry(HOME, PLANTS);
    let shown = app.found(&api, "PROPFIND", &place, 1, WHAT_CALENDARS).await;
    for href in [&place, &task] {
        assert!(rights(&shown, href).contains(&"write-content".to_owned()));
        assert!(!rights(&shown, href).contains(&"unbind".to_owned()));
    }
    assert!(rights(&shown, &place).contains(&"bind".to_owned()));
    assert!(!rights(&shown, &task).contains(&"bind".to_owned()));
    let home = app
        .found(&api, "PROPFIND", HOME_SET, 0, WHAT_CALENDARS)
        .await;
    assert!(!rights(&home, HOME_SET).contains(&"write-content".to_owned()));

    api.must(ALLAN, 20, repeat_daily(PLANTS)).await;
    let shown = app.found(&api, "PROPFIND", &place, 1, WHAT_CALENDARS).await;
    assert!(!rights(&shown, &task).contains(&"write-content".to_owned()));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_can_neither_delete_a_task_nor_recolour_a_project(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = calendar(HOME);
    let reply = app.dav(&api, "DELETE", &entry(HOME, PLANTS), 0, "").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(api.tasks(ALLAN, HOME).await.len(), 1);
    let colour = r#"<A:propertyupdate xmlns:A="DAV:"><A:set><A:prop><D:calendar-color xmlns:D="http://apple.com/ns/ical/">#FF0000</D:calendar-color></A:prop></A:set></A:propertyupdate>"#;
    let coloured = app.found(&api, "PROPPATCH", &place, 0, colour).await;
    assert_eq!(coloured.of(&place).missing(), ["calendar-color"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_whole_day_task_is_a_whole_day_event(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let reply = app.get(&api, &entry(HOME, PLANTS)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.headers["content-type"],
        "text/calendar; charset=utf-8"
    );
    let expected = [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Sysler//Tasks//EN",
        "BEGIN:VEVENT",
        &format!("UID:{}", own_name(PLANTS)),
        "DTSTAMP:20200101T000000Z",
        "DTSTART;VALUE=DATE:20270115",
        "DTEND;VALUE=DATE:20270116",
        "SUMMARY:Water plants",
        "TRANSP:TRANSPARENT",
        "END:VEVENT",
        "END:VCALENDAR",
        "",
    ]
    .join("\r\n");
    assert_eq!(reply.body, expected);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_task_with_a_time_lasts_half_an_hour_at_the_right_moment(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let seen = json!({"date": "2027-01-15", "time": null, "zone": "Europe/Copenhagen"});
    for (id, date, time, starts, ends) in [
        (
            20,
            "2027-01-15",
            "18:00:00",
            "20270115T170000Z",
            "20270115T173000Z",
        ),
        (
            21,
            "2027-07-15",
            "18:00:00",
            "20270715T160000Z",
            "20270715T163000Z",
        ),
        (
            22,
            "2027-12-31",
            "23:45:00",
            "20271231T224500Z",
            "20271231T231500Z",
        ),
    ] {
        let seen = match id {
            20 => seen.clone(),
            21 => json!({"date": "2027-01-15", "time": "18:00:00", "zone": "Europe/Copenhagen"}),
            _ => json!({"date": "2027-07-15", "time": "18:00:00", "zone": "Europe/Copenhagen"}),
        };
        api.must(ALLAN, id, due(PLANTS, seen, date, Some(time)))
            .await;
        let shown = app.get(&api, &entry(HOME, PLANTS)).await.body;
        let shown = shown.as_str().unwrap();
        assert!(
            shown.contains(&format!("DTSTART:{starts}\r\nDTEND:{ends}\r\n")),
            "{shown}"
        );
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_open_tasks_with_a_date_are_shown(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, create_task(HOME, LIBRARY, "Return books"))
        .await;
    let shown = app
        .found(&api, "PROPFIND", &calendar(HOME), 1, VERSIONS)
        .await;
    assert_eq!(shown.hrefs(), [calendar(HOME), entry(HOME, PLANTS)]);
    api.must(ALLAN, 21, set_due(LIBRARY, "2027-01-16")).await;
    api.must(ALLAN, 22, complete(PLANTS)).await;
    let shown = app
        .found(&api, "PROPFIND", &calendar(HOME), 1, VERSIONS)
        .await;
    assert_eq!(shown.hrefs(), [calendar(HOME), entry(HOME, LIBRARY)]);
    let gone = app.get(&api, &entry(HOME, PLANTS)).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    api.must(
        ALLAN,
        23,
        json!({"type": "delete_task", "task": uuid(LIBRARY)}),
    )
    .await;
    let shown = app
        .found(&api, "PROPFIND", &calendar(HOME), 1, VERSIONS)
        .await;
    assert_eq!(shown.hrefs(), [calendar(HOME)]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_repeating_task_shows_only_its_next_time(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, repeat_daily(PLANTS)).await;
    let before = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    assert_eq!(before.hrefs(), [entry(HOME, PLANTS)]);
    api.must(ALLAN, 21, complete(PLANTS)).await;
    let after = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    let [next] = after.hrefs().try_into().unwrap();
    assert_ne!(next, entry(HOME, PLANTS));
    assert!(!after.of(&next).text("calendar-data").contains("RRULE"));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_fetches_only_what_changed(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, create_task(HOME, LIBRARY, "Return books"))
        .await;
    api.must(ALLAN, 21, set_due(LIBRARY, "2027-01-16")).await;
    let place = calendar(HOME);
    let first = app
        .found(&api, "REPORT", &place, 1, &changes_after(""))
        .await;
    assert_eq!(first.hrefs(), [entry(HOME, PLANTS), entry(HOME, LIBRARY)]);
    let token = first.sync_token();
    let shown = app.found(&api, "PROPFIND", &place, 0, WHAT_CALENDARS).await;
    assert_eq!(shown.of(&place).text("sync-token"), token);
    assert_eq!(shown.of(&place).text("getctag"), token);

    let nothing = app
        .found(&api, "REPORT", &place, 1, &changes_after(&token))
        .await;
    assert_eq!(nothing.hrefs(), [""; 0]);
    assert_eq!(nothing.sync_token(), token);

    api.must(
        ALLAN,
        22,
        rename(LIBRARY, "Return books", "Return all books"),
    )
    .await;
    api.must(ALLAN, 23, complete(PLANTS)).await;
    let changes = app
        .found(&api, "REPORT", &place, 1, &changes_after(&token))
        .await;
    assert_eq!(changes.gone(), [entry(HOME, PLANTS)]);
    assert_ne!(
        changes.of(&entry(HOME, LIBRARY)).text("getetag"),
        first.of(&entry(HOME, LIBRARY)).text("getetag")
    );
    assert_ne!(changes.sync_token(), token);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_unknown_sync_token_makes_the_app_start_over(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = calendar(HOME);
    let token = app
        .found(&api, "REPORT", &place, 1, &changes_after(""))
        .await
        .sync_token();
    let from_the_future = format!("{token}999");
    let of_another = token.replace(&uuid(HOME), &uuid(PRIVATE));
    let from_before_tasks_were_renamed = token.replace("urn:sysler:2:", "urn:sysler:1:");
    for token in [
        "nonsense",
        "http://example.test/1",
        &from_the_future,
        &of_another,
        &from_before_tasks_were_renamed,
    ] {
        let reply = app
            .dav(&api, "REPORT", &place, 1, &changes_after(token))
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{token}");
        assert!(reply.body.to_string().contains("valid-sync-token"));
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_same_task_gives_the_same_bytes_and_version_every_time(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let href = entry(HOME, PLANTS);
    let once = app.get(&api, &href).await;
    let version = once.headers["etag"].to_str().unwrap().to_owned();
    api.must(ALLAN, 20, json!({"type": "set_priority", "task": uuid(PLANTS), "priority": {"seen": "normal", "to": "high"}})).await;
    let twice = app.get(&api, &href).await;
    assert_eq!(once.body, twice.body);
    assert_eq!(twice.headers["etag"], version.as_str());

    let place = calendar(HOME);
    for (method, body) in [
        ("REPORT", fetch(&[&href])),
        ("REPORT", EVERY_EVENT.to_owned()),
    ] {
        let found = app.found(&api, method, &place, 1, &body).await;
        assert_eq!(found.of(&href).text("getetag"), version);
        assert_eq!(
            found.of(&href).text("calendar-data"),
            once.body.as_str().unwrap()
        );
    }
    let partner = app_of(&api, PARTNER).await;
    assert_eq!(
        partner.get(&api, &href).await.headers["etag"],
        version.as_str()
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn fetching_several_says_which_are_gone(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let there = entry(HOME, PLANTS);
    let with_host = format!("https://sysler.example.test{there}");
    let gone = entry(HOME, LIBRARY);
    let elsewhere = entry(PRIVATE, PLANTS);
    let nonsense = "/dav/%2e%2e/secrets";
    let body = fetch(&[&there, &with_host, &gone, &elsewhere, nonsense]);
    let found = app.found(&api, "REPORT", &calendar(HOME), 1, &body).await;
    assert_eq!(found.gone(), [&gone, &elsewhere, nonsense]);
    assert!(
        found
            .of(&there)
            .text("calendar-data")
            .contains("Water plants")
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_period_shows_only_what_is_in_it(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, create_task(HOME, LIBRARY, "Return books"))
        .await;
    api.must(
        ALLAN,
        21,
        due(LIBRARY, Value::Null, "2027-01-20", Some("18:00:00")),
    )
    .await;
    let in_period = async |range: &str| {
        let body = EVERY_EVENT.replace(
            r#"name="VEVENT"/>"#,
            &format!(r#"name="VEVENT"><C:time-range {range}/></C:comp-filter>"#),
        );
        app.found(&api, "REPORT", &calendar(HOME), 1, &body)
            .await
            .hrefs()
    };
    let (plants, library) = (entry(HOME, PLANTS), entry(HOME, LIBRARY));
    for (range, expected) in [
        (
            r#"start="20270101T000000Z" end="20270201T000000Z""#,
            vec![&plants, &library],
        ),
        (r#"start="20270115T225959Z""#, vec![&plants, &library]),
        (r#"start="20270115T230000Z""#, vec![&library]),
        (r#"end="20270114T230000Z""#, vec![]),
        (
            r#"start="20270120T172959Z" end="20270121T000000Z""#,
            vec![&library],
        ),
        (r#"start="20270120T173000Z" end="20270121T000000Z""#, vec![]),
    ] {
        assert_eq!(
            in_period(range).await.iter().collect::<Vec<_>>(),
            expected,
            "{range}"
        );
    }
    let tasks = EVERY_EVENT.replace("VEVENT", "VTODO");
    let found = app.found(&api, "REPORT", &calendar(HOME), 1, &tasks).await;
    assert_eq!(found.hrefs(), [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_hidden_project_looks_the_same_as_one_that_does_not_exist(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(PARTNER, 20, create_project(PRIVATE, "Surprise"))
        .await;
    api.must(PARTNER, 21, create_task(PRIVATE, LIBRARY, "Buy a present"))
        .await;
    api.must(PARTNER, 22, set_due(LIBRARY, "2027-01-16")).await;
    let home = app
        .found(&api, "PROPFIND", HOME_SET, 1, WHAT_CALENDARS)
        .await;
    assert_eq!(home.hrefs(), [HOME_SET, &calendar(HOME)]);
    let (hidden, missing) = (PRIVATE, 0x999);
    for (method, body) in [
        ("GET", String::new()),
        ("PROPFIND", WHAT_CALENDARS.to_owned()),
        ("REPORT", EVERY_EVENT.to_owned()),
        ("REPORT", changes_after("")),
        (
            "REPORT",
            changes_after(&format!("urn:sysler:2:{}:0:1", uuid(PRIVATE))),
        ),
        ("PUT", String::new()),
        ("DELETE", String::new()),
        ("PROPPATCH", String::new()),
    ] {
        for place in [calendar, |project| entry(project, LIBRARY)] {
            let [one, other] = [hidden, missing].map(place);
            let one = app.dav(&api, method, &one, 1, &body).await;
            let other = app.dav(&api, method, &other, 1, &body).await;
            assert_eq!(one.status, StatusCode::NOT_FOUND, "{method}");
            assert_eq!((one.status, one.body), (other.status, other.body));
        }
    }
    let theirs = format!("/dav/people/{}/", uuid(PARTNER));
    let reply = app
        .dav(&api, "PROPFIND", &theirs, 0, WHERE_ARE_MY_CALENDARS)
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn losing_access_or_archiving_takes_the_calendar_away(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let partner = app_of(&api, PARTNER).await;
    assert_eq!(
        partner.get(&api, &entry(HOME, PLANTS)).await.status,
        StatusCode::OK
    );
    api.must(
        ALLAN,
        20,
        json!({"type": "remove_member", "project": uuid(HOME), "user": uuid(PARTNER)}),
    )
    .await;
    assert_eq!(
        partner.get(&api, &entry(HOME, PLANTS)).await.status,
        StatusCode::NOT_FOUND
    );
    api.must(
        ALLAN,
        21,
        json!({"type": "archive_project", "project": uuid(HOME), "archived": true}),
    )
    .await;
    let home = app
        .found(&api, "PROPFIND", HOME_SET, 1, WHAT_CALENDARS)
        .await;
    assert_eq!(home.hrefs(), [HOME_SET]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn odd_characters_in_a_title_do_not_break_the_calendar(pool: PgPool) {
    let api = shared_home(pool).await;
    let title = format!(
        "Buy; eggs, <b>&amp;</b> \\ \u{b}\u{1}\u{ffff}\nBEGIN:VEVENT\r\n{}",
        "æ😀".repeat(40)
    );
    api.must(ALLAN, 20, create_task(HOME, LIBRARY, &title))
        .await;
    api.must(ALLAN, 21, set_due(LIBRARY, "2027-01-16")).await;
    let app = app_of(&api, ALLAN).await;
    let found = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    let data = found.of(&entry(HOME, LIBRARY)).text("calendar-data");
    assert!(data.split("\r\n").all(|line| line.len() <= 75), "{data}");
    let unfolded = data.replace("\r\n ", "");
    let summary = unfolded
        .split("\r\n")
        .find(|line| line.starts_with("SUMMARY"))
        .unwrap();
    let expected = format!(
        r"SUMMARY:Buy\; eggs\, <b>&amp\;</b> \\ \nBEGIN:VEVENT\n{}",
        "æ😀".repeat(40)
    );
    assert_eq!(summary, expected);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn unreadable_requests_are_refused(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = calendar(HOME);
    for (method, body, expected) in [
        ("PROPFIND", "<propfind", StatusCode::BAD_REQUEST),
        ("PROPFIND", "<other xmlns='DAV:'/>", StatusCode::BAD_REQUEST),
        ("REPORT", "", StatusCode::BAD_REQUEST),
        (
            "REPORT",
            "<D:expand-property xmlns:D='DAV:'/>",
            StatusCode::FORBIDDEN,
        ),
        ("MKCALENDAR", "", StatusCode::METHOD_NOT_ALLOWED),
        ("LOCK", "", StatusCode::METHOD_NOT_ALLOWED),
    ] {
        let reply = app.dav(&api, method, &place, 0, body).await;
        assert_eq!(reply.status, expected, "{method} {body}");
    }
    let nested = "<a>".repeat(1_000);
    let reply = app.dav(&api, "PROPFIND", &place, 0, &nested).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    let huge = " ".repeat(2 * 1024 * 1024);
    let reply = app.dav(&api, "PROPFIND", &place, 0, &huge).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    for path in [
        "/dav/x/",
        "/dav/calendars/x/",
        "/dav/people/x/",
        "/dav/calendars/../../v1/me",
    ] {
        let reply = app.dav(&api, "PROPFIND", path, 0, WHO_AM_I).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_small_request_cannot_ask_for_an_enormous_amount_of_work(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let asking_for = |declared: &str, names: &str| {
        format!(r#"<propfind xmlns="DAV:"{declared}><prop>{names}</prop></propfind>"#)
    };
    let numbered = |count: usize, write: fn(usize) -> String| (0..count).map(write).collect();
    let long_namespace = format!(r#" xmlns:x="{}""#, "x".repeat(1_000));
    let spaced_out = format!(" xmlns:x\n =\n '{}'", "x".repeat(1_000));
    let many_namespaces: String = numbered(300, |at| format!(r#" xmlns:n{at}="urn:{at}""#));
    let some_namespaces: String = numbered(100, |at| format!(r#" xmlns:n{at}="urn:{at}""#));
    let many_names: String = numbered(500, |at| format!("<p{at}/>"));
    let long_name = format!("<{}/>", "x".repeat(20_000));
    let many_tags = "<getetag/>".repeat(5_000);
    for (what, body) in [
        ("a long namespace", asking_for(&long_namespace, "<x:a/>")),
        ("a hidden long namespace", asking_for(&spaced_out, "<x:a/>")),
        (
            "many namespaces",
            asking_for(&many_namespaces, "<getetag/>"),
        ),
        (
            "many tags in many namespaces",
            asking_for(&some_namespaces, &"<getetag/>".repeat(1_000)),
        ),
        ("many names", asking_for("", &many_names)),
        ("a long name", asking_for("", &long_name)),
        ("many tags", asking_for("", &many_tags)),
    ] {
        let reply = app.dav(&api, "PROPFIND", &calendar(HOME), 1, &body).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE, "{what}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn asking_twice_for_the_same_gives_it_once(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let there = entry(HOME, PLANTS);
    let with_host = format!("https://sysler.example.test{there}");
    let gone = entry(HOME, LIBRARY);
    let body = fetch(&[&there, &gone, &there, &with_host, &gone]);
    let found = app.found(&api, "REPORT", &calendar(HOME), 1, &body).await;
    assert_eq!(found.hrefs(), [there, gone]);
    let twice = r#"<propfind xmlns="DAV:"><prop><getetag/><getetag/></prop></propfind>"#;
    let reply = app.dav(&api, "PROPFIND", &calendar(HOME), 1, twice).await;
    let body = reply.body.as_str().unwrap();
    assert_eq!(body.matches("<D:getetag").count(), 2, "{body}");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_can_fetch_a_thousand_entries_in_one_go(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let hrefs: Vec<String> = (0..1_000).map(|task| entry(HOME, 0x9000 + task)).collect();
    let hrefs: Vec<&str> = hrefs.iter().map(String::as_str).collect();
    let body = fetch(&hrefs);
    let found = app.found(&api, "REPORT", &calendar(HOME), 1, &body).await;
    assert_eq!(found.gone().len(), 1_000);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_may_declare_a_namespace_on_every_property_as_apple_does(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let names: String = (0..60)
        .map(|at| format!(r#"<C:p{at} xmlns:C="http://calendarserver.org/ns/"/>"#))
        .collect();
    let body = format!(
        r#"<A:propfind xmlns:A="DAV:"><A:prop><A:displayname/>{names}</A:prop></A:propfind>"#
    );
    let found = app.found(&api, "PROPFIND", HOME_SET, 1, &body).await;
    assert_eq!(found.of(&calendar(HOME)).text("displayname"), "Home");
}

async fn show_in_apps(api: &Api, user: u128, project: u128, is_shown: bool) -> StatusCode {
    let path = format!("/v1/app-projects/{}", uuid(project));
    let body = json!({"is_shown": is_shown});
    let reply = api
        .call(user, axum::http::Method::PUT, &path, Some(body))
        .await;
    reply.status
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_project_left_out_is_gone_from_the_apps_of_that_person_only(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let partner = app_of(&api, PARTNER).await;
    let shown = api.get(ALLAN, "/v1/app-projects").await;
    let everything = shown.body.as_array().unwrap();
    assert!(everything.iter().all(|one| one["is_shown"] == true));

    assert_eq!(show_in_apps(&api, ALLAN, HOME, false).await, StatusCode::OK);
    let listed = api.get(ALLAN, "/v1/app-projects").await;
    let home = json!({"project": uuid(HOME), "is_shown": false});
    assert!(listed.body.as_array().unwrap().contains(&home));
    let home_set = app
        .found(&api, "PROPFIND", HOME_SET, 1, WHAT_CALENDARS)
        .await;
    assert!(!home_set.hrefs().contains(&calendar(HOME)));
    let missing = [calendar(0xdead), entry(0xdead, PLANTS)];
    let left_out = [calendar(HOME), entry(HOME, PLANTS)];
    for (left_out, missing) in left_out.iter().zip(&missing) {
        for (method, body) in [("PROPFIND", VERSIONS), ("REPORT", EVERY_EVENT), ("GET", "")] {
            let hidden = app.dav(&api, method, left_out, 0, body).await;
            let unknown = app.dav(&api, method, missing, 0, body).await;
            assert_eq!(hidden.status, StatusCode::NOT_FOUND, "{method}");
            assert_eq!((hidden.status, hidden.body), (unknown.status, unknown.body));
        }
    }
    let theirs = partner.get(&api, &entry(HOME, PLANTS)).await;
    assert_eq!(theirs.status, StatusCode::OK);

    assert_eq!(show_in_apps(&api, ALLAN, HOME, true).await, StatusCode::OK);
    let back = app.get(&api, &entry(HOME, PLANTS)).await;
    assert_eq!(back.status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn choosing_a_project_one_cannot_see_is_like_choosing_one_that_does_not_exist(pool: PgPool) {
    let (api, _) = home_with_a_dated_task(pool).await;
    let outsider = 0xbad;
    for project in [HOME, 0xdead] {
        assert_eq!(
            show_in_apps(&api, outsider, project, false).await,
            StatusCode::NOT_FOUND
        );
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_calendar_has_the_colour_of_its_project(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let body = r#"<propfind xmlns="DAV:"><prop><I:calendar-color xmlns:I="http://apple.com/ns/ical/"/></prop></propfind>"#;
    let found = app.found(&api, "PROPFIND", &calendar(HOME), 0, body).await;
    let colour = found.of(&calendar(HOME)).text("calendar-color");
    assert!(colour.starts_with('#') && colour.len() == 7, "{colour}");
}

fn event(task: u128, lines: &[&str]) -> String {
    let uid = format!("UID:{}", own_name(task));
    let start = ["BEGIN:VCALENDAR", "VERSION:2.0", "BEGIN:VEVENT", &uid];
    let end = ["END:VEVENT", "END:VCALENDAR", ""];
    [&start[..], lines, &end[..]].concat().join("\r\n")
}

fn event_on(day: &str, title: &str) -> String {
    let (start, title) = (
        format!("DTSTART;VALUE=DATE:{day}"),
        format!("SUMMARY:{title}"),
    );
    event(PLANTS, &[&start, &title])
}

async fn version(api: &Api, app: &App) -> String {
    let reply = app.get(api, &entry(HOME, PLANTS)).await;
    reply.headers["etag"].to_str().unwrap().to_owned()
}

async fn plants(api: &Api) -> Value {
    api.task(ALLAN, PLANTS).await.body
}

fn at(date: &str, time: Option<&str>) -> Value {
    json!({"date": date, "time": time, "zone": "Europe/Copenhagen"})
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn moving_and_renaming_an_entry_changes_the_task(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    let seen = version(&api, &app).await;
    let file = event_on("20270120", "Water plants\\, all of them");
    let saved = app.save(&api, &place, Some(&seen), &file).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let task = plants(&api).await;
    assert_eq!(task["title"], "Water plants, all of them");
    assert_eq!(task["due"], at("2027-01-20", None));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_is_not_given_a_version_for_a_file_sysler_wrote_differently(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    let file = event_on("20270120", "Water plants");
    let saved = app.save(&api, &place, None, &file).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT);
    assert!(!saved.headers.contains_key("etag"));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_time_from_any_zone_is_kept_in_the_zone_of_the_task(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    for (start, date, time) in [
        ("DTSTART:20270120T073000Z", "2027-01-20", "08:30:00"),
        (
            "DTSTART;TZID=America/New_York:20270121T200000",
            "2027-01-22",
            "02:00:00",
        ),
        (
            "DTSTART;TZID=Europe/Copenhagen:20270701T090000",
            "2027-07-01",
            "09:00:00",
        ),
        ("DTSTART:20270123T101500", "2027-01-23", "10:15:00"),
    ] {
        let file = event(PLANTS, &[start, "DURATION:PT2H", "SUMMARY:Water plants"]);
        let saved = app.save(&api, &place, None, &file).await;
        assert_eq!(
            saved.status,
            StatusCode::NO_CONTENT,
            "{start}: {}",
            saved.body
        );
        assert_eq!(plants(&api).await["due"], at(date, Some(time)), "{start}");
    }
    let whole_day = event_on("20270124", "Water plants");
    app.save(&api, &place, None, &whole_day).await;
    assert_eq!(plants(&api).await["due"], at("2027-01-24", None));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_zone_nobody_knows_is_refused_and_not_guessed(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let before = plants(&api).await;
    let start = "DTSTART;TZID=Nowhere/Land:20270121T200000";
    let file = event(PLANTS, &[start, "SUMMARY:Water plants"]);
    let saved = app.save(&api, &entry(HOME, PLANTS), None, &file).await;
    assert_eq!(saved.status, StatusCode::FORBIDDEN);
    assert_eq!(plants(&api).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn saving_what_the_app_was_given_changes_nothing(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    let in_the_hour_that_is_skipped = due(
        PLANTS,
        at("2027-01-15", None),
        "2027-03-28",
        Some("02:30:00"),
    );
    api.must(ALLAN, 20, in_the_hour_that_is_skipped).await;
    let title = "One, two; three\\four\nfive ".to_owned() + &"æ".repeat(300);
    api.must(ALLAN, 21, rename(PLANTS, "Water plants", &title))
        .await;
    let before = plants(&api).await;
    let given = app.get(&api, &place).await;
    let file = given.body.as_str().unwrap();
    let saved = app.save(&api, &place, None, file).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    assert_eq!(plants(&api).await, before);
    assert_eq!(given.headers["etag"], version(&api, &app).await.as_str());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_that_missed_a_change_is_told_and_overwrites_nothing(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let seen = version(&api, &app).await;
    api.must(
        PARTNER,
        20,
        rename(PLANTS, "Water plants", "Water the ferns"),
    )
    .await;
    let file = event_on("20270120", "Water plants");
    let place = entry(HOME, PLANTS);
    let saved = app.save(&api, &place, Some(&seen), &file).await;
    assert_eq!(saved.status, StatusCode::PRECONDITION_FAILED);
    let task = plants(&api).await;
    assert_eq!(task["title"], "Water the ferns");
    assert_eq!(task["due"], at("2027-01-15", None));

    let unreadable = app.save(&api, &place, Some("garbage"), &file).await;
    assert_eq!(unreadable.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_repeating_task_cannot_be_changed_from_an_app(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, repeat_daily(PLANTS)).await;
    let before = plants(&api).await;
    let file = event_on("20270120", "Water plants");
    let saved = app.save(&api, &entry(HOME, PLANTS), None, &file).await;
    assert_eq!(saved.status, StatusCode::FORBIDDEN);
    assert_eq!(plants(&api).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_viewer_sees_a_read_only_calendar_and_cannot_save(pool: PgPool) {
    let (api, _) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, share(HOME, VIEWER, "viewer")).await;
    let app = app_of(&api, VIEWER).await;
    let place = calendar(HOME);
    let task = entry(HOME, PLANTS);
    let shown = app.found(&api, "PROPFIND", &place, 1, WHAT_CALENDARS).await;
    for href in [&place, &task] {
        let rights = rights(&shown, href);
        assert_eq!(rights, ["read", "read-current-user-privilege-set"]);
    }
    let before = plants(&api).await;
    let file = event_on("20270120", "Mine now");
    let saved = app.save(&api, &task, None, &file).await;
    assert_eq!(saved.status, StatusCode::FORBIDDEN);
    assert_eq!(plants(&api).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn saving_in_a_project_one_cannot_see_is_like_saving_in_none(pool: PgPool) {
    let (api, _) = home_with_a_dated_task(pool).await;
    let app = app_of(&api, OUTSIDER).await;
    let file = event_on("20270120", "Mine now");
    let hidden = app.save(&api, &entry(HOME, PLANTS), None, &file).await;
    let missing = app.save(&api, &entry(0x999, PLANTS), None, &file).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!((hidden.status, hidden.body), (missing.status, missing.body));
    assert_eq!(plants(&api).await["title"], "Water plants");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn what_a_task_has_no_room_for_is_refused_and_not_half_saved(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let before = plants(&api).await;
    let place = entry(HOME, PLANTS);
    let day = "DTSTART;VALUE=DATE:20270120";
    for line in [
        "RRULE:FREQ=DAILY",
        "RDATE;VALUE=DATE:20270122",
        "RECURRENCE-ID;VALUE=DATE:20270120",
        "ATTENDEE:mailto:someone@example.test",
        "LOCATION:The garden",
        "DESCRIPTION:Not the cactus",
        "STATUS:CANCELLED",
    ] {
        let file = event(PLANTS, &[day, "SUMMARY:Water plants", line]);
        let saved = app.save(&api, &place, None, &file).await;
        assert_eq!(saved.status, StatusCode::FORBIDDEN, "{line}");
    }
    let too_long = "x".repeat(20_000);
    for file in [
        String::new(),
        "nothing like a calendar".to_owned(),
        event(PLANTS, &["SUMMARY:No date"]),
        event(PLANTS, &[day]),
        event(PLANTS, &[day, "SUMMARY:   "]),
        event_on("20270120", &too_long),
        event(0x999, &[day, "SUMMARY:Another task"]),
        event_on("20270120", "Twice").repeat(2),
        event_on("20270120", "A calendar task").replace("VEVENT", "VTODO"),
    ] {
        let saved = app.save(&api, &place, None, &file).await;
        assert_eq!(saved.status, StatusCode::FORBIDDEN, "{file:.200}");
    }
    assert_eq!(plants(&api).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn alarms_and_blank_fields_an_app_adds_by_itself_do_no_harm(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let file = event(
        PLANTS,
        &[
            "DTSTART;VALUE=DATE:20270120",
            "SUMMARY:Water plants",
            "DESCRIPTION:",
            "LOCATION:",
            "STATUS:CONFIRMED",
            "SEQUENCE:3",
            "BEGIN:VALARM",
            "ACTION:DISPLAY",
            "DESCRIPTION:Reminder",
            "TRIGGER:-PT15M",
            "END:VALARM",
        ],
    );
    let saved = app.save(&api, &entry(HOME, PLANTS), None, &file).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let task = plants(&api).await;
    assert_eq!(task["due"], at("2027-01-20", None));
    assert_eq!(task["reminder"], Value::Null);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_cannot_save_in_a_project_left_out_or_archived(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    let file = event_on("20270120", "Water the ferns");
    show_in_apps(&api, ALLAN, HOME, false).await;
    let left_out = app.save(&api, &place, None, &file).await;
    assert_eq!(left_out.status, StatusCode::NOT_FOUND);
    show_in_apps(&api, ALLAN, HOME, true).await;
    let archive = json!({"type": "archive_project", "project": uuid(HOME), "archived": true});
    api.must(ALLAN, 30, archive).await;
    let archived = app.save(&api, &place, None, &file).await;
    assert_eq!(archived.status, StatusCode::NOT_FOUND);
    assert_eq!(plants(&api).await["title"], "Water plants");
}

const DENTIST: &str = "20270120T073000Z-4242@phone.example";

fn new_event(uid: &str, lines: &[&str]) -> String {
    event(PLANTS, lines).replace(&own_name(PLANTS), uid)
}

fn dentist() -> String {
    let start = "DTSTART;TZID=Europe/Copenhagen:20270120T083000";
    new_event(DENTIST, &[start, "SUMMARY:Dentist"])
}

fn in_home(name: &str) -> String {
    format!("{}{name}", calendar(HOME))
}

async fn titled(api: &Api, title: &str) -> Vec<Value> {
    let mut tasks = api.tasks(ALLAN, HOME).await;
    tasks.retain(|task| task["title"] == title);
    tasks
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_event_becomes_a_task_and_keeps_the_name_and_id_the_app_gave_it(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let start = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    assert_eq!(start.hrefs().len(), 1);
    let token = app
        .found(&api, "PROPFIND", &calendar(HOME), 0, WHAT_CALENDARS)
        .await
        .of(&calendar(HOME))
        .text("sync-token");

    let place = in_home(&format!("{DENTIST}.ics"));
    let added = app.add(&api, &place, &dentist()).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    assert!(!added.headers.contains_key("etag"));
    let [task] = titled(&api, "Dentist").await.try_into().unwrap();
    assert_eq!(task["due"], at("2027-01-20", Some("08:30:00")));

    let shown_as = in_home("20270120T073000Z-4242%40phone.example.ics");
    let file = app.get(&api, &shown_as).await;
    let text = file.body.as_str().unwrap().to_owned();
    assert!(text.contains(&format!("UID:{DENTIST}\r\n")), "{text}");
    let changed = app
        .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(&token))
        .await;
    assert_eq!(changed.hrefs(), [shown_as.as_str()]);
    let fetched = app
        .found(&api, "REPORT", &calendar(HOME), 0, &fetch(&[&place]))
        .await;
    assert_eq!(fetched.of(&shown_as).text("calendar-data"), text);

    let id = task["id"].as_str().unwrap();
    for other_name in [format!("{id}.ics"), format!("sysler-{id}.ics")] {
        let reply = app.get(&api, &in_home(&other_name)).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    let moved = dentist().replace("20270120T083000", "20270121T100000");
    let saved = app.save(&api, &place, None, &moved).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let [task] = titled(&api, "Dentist").await.try_into().unwrap();
    assert_eq!(task["due"], at("2027-01-21", Some("10:00:00")));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_event_sent_twice_becomes_one_task(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = in_home("dentist.ics");
    let (one, two) = (dentist(), dentist());
    let (first, second) = tokio::join!(
        app.save(&api, &place, None, &one),
        app.save(&api, &place, None, &two)
    );
    let worked = [first.status, second.status]
        .iter()
        .filter(|status| status.is_success())
        .count();
    assert!(worked >= 1, "{} {}", first.status, second.status);
    let again = app.add(&api, &place, &dentist()).await;
    assert_eq!(again.status, StatusCode::PRECONDITION_FAILED);
    let elsewhere = app.add(&api, &in_home("other.ics"), &dentist()).await;
    assert_eq!(elsewhere.status, StatusCode::FORBIDDEN);
    assert!(elsewhere.body.as_str().unwrap().contains("no-uid-conflict"));
    assert_eq!(titled(&api, "Dentist").await.len(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_whole_day_event_takes_the_zone_the_person_already_uses(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let day = new_event("a", &["DTSTART;VALUE=DATE:20270120", "SUMMARY:Holiday"]);
    let utc = new_event("b", &["DTSTART:20270120T073000Z", "SUMMARY:Call"]);
    for (name, file) in [("a.ics", day), ("b.ics", utc)] {
        let added = app.add(&api, &in_home(name), &file).await;
        assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    }
    assert_eq!(
        titled(&api, "Holiday").await[0]["due"],
        at("2027-01-20", None)
    );
    let call = at("2027-01-20", Some("08:30:00"));
    assert_eq!(titled(&api, "Call").await[0]["due"], call);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_event_that_does_not_fit_a_task_is_not_added(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let day = "DTSTART;VALUE=DATE:20270120";
    let line_break_in_the_id = new_event("a\\nSUMMARY:b", &[day, "SUMMARY:Odd"]);
    for file in [
        new_event("a", &[day, "SUMMARY:Bins", "RRULE:FREQ=WEEKLY"]),
        new_event(
            "a",
            &[day, "SUMMARY:Party", "ATTENDEE:mailto:x@example.test"],
        ),
        new_event("a", &[day, "SUMMARY:Dentist", "LOCATION:Main Street 1"]),
        new_event("a", &[day]),
        new_event(&"a".repeat(300), &[day, "SUMMARY:Long"]),
        new_event("", &[day, "SUMMARY:Nameless"]),
        line_break_in_the_id,
    ] {
        let added = app.add(&api, &in_home("a.ics"), &file).await;
        assert_eq!(added.status, StatusCode::FORBIDDEN, "{file:.300}");
    }
    let file = dentist();
    for name in [&"a".repeat(300), "a%2Fb", "a%0Ab", "a%FF", "a%2", "%2E%2E"] {
        let added = app.add(&api, &in_home(&format!("{name}.ics")), &file).await;
        assert!(added.status.is_client_error(), "{name}: {}", added.status);
    }
    assert_eq!(api.tasks(ALLAN, HOME).await.len(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_people_who_may_change_a_project_add_to_it(pool: PgPool) {
    let (api, _) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, share(HOME, VIEWER, "viewer")).await;
    let place = in_home("dentist.ics");
    for (user, expected) in [
        (VIEWER, StatusCode::FORBIDDEN),
        (OUTSIDER, StatusCode::NOT_FOUND),
        (PARTNER, StatusCode::CREATED),
    ] {
        let app = app_of(&api, user).await;
        let added = app.add(&api, &place, &dentist()).await;
        assert_eq!(added.status, expected, "{user:x}");
    }
    assert_eq!(titled(&api, "Dentist").await.len(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_name_or_id_used_where_one_cannot_see_is_free_to_use(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(OUTSIDER, 20, create_project(PRIVATE, "Private"))
        .await;
    let theirs = app_of(&api, OUTSIDER).await;
    let place = format!("{}dentist.ics", calendar(PRIVATE));
    let added = theirs.add(&api, &place, &dentist()).await;
    assert_eq!(added.status, StatusCode::CREATED);
    let copied = new_event(
        &uuid(PLANTS),
        &["DTSTART;VALUE=DATE:20270120", "SUMMARY:Same id"],
    );
    let place = format!("{}{}.ics", calendar(PRIVATE), uuid(PLANTS));
    let added = theirs.add(&api, &place, &copied).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);

    let added = app.add(&api, &in_home("dentist.ics"), &dentist()).await;
    assert_eq!(added.status, StatusCode::CREATED);
    assert_eq!(plants(&api).await["title"], "Water plants");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn copying_a_task_into_another_calendar_does_not_make_a_second_one(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, create_project(PRIVATE, "Private"))
        .await;
    let file = event_on("20270120", "Water plants");
    let place = entry(PRIVATE, PLANTS);
    let added = app.add(&api, &place, &file).await;
    assert_eq!(added.status, StatusCode::FORBIDDEN);
    assert!(api.tasks(ALLAN, PRIVATE).await.is_empty());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_added_task_leaves_under_the_name_the_app_knows(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = in_home("dentist.ics");
    app.add(&api, &place, &dentist()).await;
    let [task] = titled(&api, "Dentist").await.try_into().unwrap();
    let id = u128::from_str_radix(&task["id"].as_str().unwrap().replace('-', ""), 16).unwrap();
    let token = app
        .found(&api, "PROPFIND", &calendar(HOME), 0, WHAT_CALENDARS)
        .await
        .of(&calendar(HOME))
        .text("sync-token");
    api.must(ALLAN, 30, complete(id)).await;
    let changed = app
        .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(&token))
        .await;
    assert_eq!(changed.gone(), [place.as_str()]);
    let gone = app
        .save(&api, &in_home("never.ics"), Some("\"a\""), &dentist())
        .await;
    assert_eq!(gone.status, StatusCode::PRECONDITION_FAILED);
}

const EVERY_SECOND_OF_THE_YEAR: &str = "BYDAY=MO,TU,WE,TH,FR,SA,SU";

fn up_to(end: u32) -> String {
    let numbers: Vec<String> = (0..end).map(|number| number.to_string()).collect();
    numbers.join(",")
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn nothing_beside_the_event_is_worked_out_or_mistaken_for_it(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let before = plants(&api).await;
    let busy = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VFREEBUSY\r\nDTSTART:20300101T000000Z\r\nRRULE:FREQ=YEARLY;{EVERY_SECOND_OF_THE_YEAR};BYHOUR={};BYMINUTE={};BYSECOND={}\r\nEND:VFREEBUSY\r\n",
        up_to(24),
        up_to(60),
        up_to(60)
    );
    let file = event_on("20270120", "Water plants").replacen("BEGIN:VCALENDAR\r\n", &busy, 1);
    let begun = std::time::Instant::now();
    let saved = app.save(&api, &entry(HOME, PLANTS), None, &file).await;
    assert_eq!(saved.status, StatusCode::FORBIDDEN);
    assert!(begun.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(plants(&api).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn of_two_saves_at_once_with_the_same_version_only_one_wins(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let place = entry(HOME, PLANTS);
    for round in 0..10 {
        let seen = version(&api, &app).await;
        let one = event_on("20270120", &format!("One {round}"));
        let two = event_on("20270121", &format!("Two {round}"));
        let (first, second) = tokio::join!(
            app.save(&api, &place, Some(&seen), &one),
            app.save(&api, &place, Some(&seen), &two)
        );
        let mut statuses = [first.status, second.status];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::NO_CONTENT, StatusCode::PRECONDITION_FAILED]
        );
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_event_whose_task_is_gone_can_be_added_again(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    api.must(ALLAN, 20, create_project(PRIVATE, "Private"))
        .await;
    let id_of = |task: &Value| {
        let id = task["id"].as_str().unwrap().replace('-', "");
        u128::from_str_radix(&id, 16).unwrap()
    };
    let same_name = in_home("dentist.ics");
    let other_name = in_home("dentist-again.ics");
    let other_calendar = format!("{}dentist.ics", calendar(PRIVATE));
    app.add(&api, &same_name, &dentist()).await;
    for (action, place, project) in [
        (30, &same_name, HOME),
        (31, &other_name, HOME),
        (32, &other_calendar, PRIVATE),
    ] {
        let mut open = api.tasks(ALLAN, HOME).await;
        open.retain(|task| task["title"] == "Dentist" && task["status"]["state"] == "open");
        let [task] = open.try_into().unwrap();
        api.must(ALLAN, action, complete(id_of(&task))).await;
        let added = app.add(&api, place, &dentist()).await;
        assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
        let shown = app
            .found(&api, "REPORT", &calendar(project), 1, EVERY_EVENT)
            .await;
        assert!(shown.hrefs().contains(place));
    }
    let gone = app.get(&api, &same_name).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_hears_that_a_task_left_even_when_its_id_is_used_again(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let (old, new) = (in_home("old.ics"), in_home("new.ics"));
    app.add(&api, &old, &dentist()).await;
    let token = app
        .found(&api, "PROPFIND", &calendar(HOME), 0, WHAT_CALENDARS)
        .await
        .of(&calendar(HOME))
        .text("sync-token");
    let [task] = titled(&api, "Dentist").await.try_into().unwrap();
    let id = u128::from_str_radix(&task["id"].as_str().unwrap().replace('-', ""), 16).unwrap();
    api.must(ALLAN, 30, complete(id)).await;
    app.add(&api, &new, &dentist()).await;
    let changed = app
        .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(&token))
        .await;
    assert_eq!(changed.gone(), [old]);
    assert!(changed.hrefs().contains(&new));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_cannot_use_a_name_or_id_that_sysler_gives_its_own_tasks(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let lines = ["DTSTART;VALUE=DATE:20270120", "SUMMARY:Copy"];
    api.must(ALLAN, 20, complete(PLANTS)).await;
    for task in [PLANTS, 0x999] {
        for (name, uid) in [
            (own_name(task), "a".to_owned()),
            ("a".to_owned(), own_name(task)),
        ] {
            let file = new_event(&uid, &lines);
            let added = app.add(&api, &in_home(&format!("{name}.ics")), &file).await;
            assert_eq!(added.status, StatusCode::FORBIDDEN, "{name} {uid}");
        }
    }
    let plain = new_event(&uuid(PLANTS), &lines);
    let place = in_home(&format!("{}.ics", uuid(PLANTS)));
    let added = app.add(&api, &place, &plain).await;
    assert_eq!(added.status, StatusCode::CREATED);
    api.must(
        ALLAN,
        21,
        json!({"type": "reopen_task", "task": uuid(PLANTS)}),
    )
    .await;
    let shown = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    let mut hrefs = shown.hrefs();
    hrefs.sort();
    assert_eq!(hrefs, [place, entry(HOME, PLANTS)]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_unrelated_change_in_the_same_moment_does_not_refuse_a_save(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let priorities = ["low", "normal", "high"];
    for round in 0..8_u8 {
        let seen = version(&api, &app).await;
        let now = plants(&api).await["priority"].clone();
        let to = priorities[usize::from(round + 1) % priorities.len()];
        let edit = json!({"type": "set_priority", "task": uuid(PLANTS), "priority": {"seen": now, "to": to}});
        let file = event_on(&format!("2027012{round}"), "Water plants");
        let place = entry(HOME, PLANTS);
        let (saved, _) = tokio::join!(
            app.save(&api, &place, Some(&seen), &file),
            api.must(ALLAN, 100 + u128::from(round), edit)
        );
        assert_eq!(saved.status, StatusCode::NO_CONTENT);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn changing_a_task_that_somebody_finished_is_a_missed_change(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let seen = version(&api, &app).await;
    api.must(PARTNER, 20, complete(PLANTS)).await;
    let file = event_on("20270120", "Water plants");
    let saved = app
        .save(&api, &entry(HOME, PLANTS), Some(&seen), &file)
        .await;
    assert_eq!(saved.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(api.tasks(ALLAN, HOME).await.len(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn what_a_person_wrote_in_an_event_is_never_dropped_silently(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let day = "DTSTART;VALUE=DATE:20270120";
    for lines in [
        &["CONFERENCE;VALUE=URI:https://meet.example.test/x"][..],
        &["COMMENT:Bring the papers"],
        &["CONTACT:Jim"],
        &["CATEGORIES:Family"],
        &["GEO:55.6;12.5"],
        &["CLASS:PRIVATE"],
        &["X-ALT-DESC;FMTTYPE=text/html:<b>Papers</b>"],
        &["DESCRIPTION:", "DESCRIPTION:Bring the papers"],
        &["CATEGORIES:,Family"],
        &["RESOURCES:Projector"],
        &["X-GOOGLE-CONFERENCE:https://meet.example.test/x"],
    ] {
        let file = new_event("a", &[&[day, "SUMMARY:Dentist"], lines].concat());
        let added = app.add(&api, &in_home("a.ics"), &file).await;
        assert_eq!(added.status, StatusCode::FORBIDDEN, "{lines:?}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn hours_around_a_clock_change_are_kept_or_refused_but_never_shifted(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let in_copenhagen = |time: &str| format!("DTSTART;TZID=Europe/Copenhagen:{time}");
    for (name, start, shown) in [
        (
            "skipped",
            in_copenhagen("20270328T023000"),
            "20270328T013000Z",
        ),
        (
            "twice",
            in_copenhagen("20271031T023000"),
            "20271031T003000Z",
        ),
        (
            "first",
            "DTSTART:20271031T003000Z".to_owned(),
            "20271031T003000Z",
        ),
    ] {
        let place = in_home(&format!("{name}.ics"));
        let file = new_event(name, &[&start, "SUMMARY:Night"]);
        let added = app.add(&api, &place, &file).await;
        assert_eq!(added.status, StatusCode::CREATED, "{name}: {}", added.body);
        let file = app.get(&api, &place).await.body;
        let starts = format!("DTSTART:{shown}\r\n");
        assert!(file.as_str().unwrap().contains(&starts), "{name}: {file}");
    }
    let second = new_event("second", &["DTSTART:20271031T013000Z", "SUMMARY:Night"]);
    let added = app.add(&api, &in_home("second.ics"), &second).await;
    assert_eq!(added.status, StatusCode::FORBIDDEN);

    let ends_in_the_skipped_hour = new_event(
        "end",
        &[
            &in_copenhagen("20270328T013000"),
            "DTEND;TZID=Europe/Copenhagen:20270328T023000",
            "SUMMARY:Night",
        ],
    );
    let added = app
        .add(&api, &in_home("end.ics"), &ends_in_the_skipped_hour)
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_event_that_could_not_be_shown_again_is_refused(pool: PgPool) {
    let (api, app) = home_with_a_dated_task(pool).await;
    let too_late = ["DTSTART;VALUE=DATE:99991230", "SUMMARY:The end"];
    let day = ["DTSTART;VALUE=DATE:20270120", "SUMMARY:Odd"];
    for (name, file) in [
        ("late", new_event("late", &too_late)),
        ("odd", new_event("odd\u{fffe}id", &day)),
    ] {
        let added = app.add(&api, &in_home(&format!("{name}.ics")), &file).await;
        assert_eq!(added.status, StatusCode::FORBIDDEN, "{name}");
    }
    let moved = event(PLANTS, &too_late);
    let saved = app.save(&api, &entry(HOME, PLANTS), None, &moved).await;
    assert_eq!(saved.status, StatusCode::FORBIDDEN);
}

const COPENHAGEN: &str = "Europe/Copenhagen";
const A_DAY: i64 = 24 * 60 * 60;

fn today() -> jiff::civil::Date {
    jiff::Timestamp::now().in_tz(COPENHAGEN).unwrap().date()
}

fn starts_on(day: jiff::civil::Date) -> String {
    format!("DTSTART;VALUE=DATE:{}\r\n", day.strftime("%Y%m%d"))
}

async fn home_with_an_overdue_task(pool: PgPool) -> (Api, App) {
    let api = shared_home(pool).await;
    let long_ago = due(PLANTS, Value::Null, "2026-12-01", Some("08:30:00"));
    api.must(ALLAN, 10, long_ago).await;
    let app = app_with_defaults(&api, ALLAN).await;
    (api, app)
}

async fn file_of_plants(api: &Api, app: &App) -> String {
    let reply = app.get(api, &entry(HOME, PLANTS)).await;
    reply.body.as_str().unwrap().to_owned()
}

async fn token_of_home(api: &Api, app: &App) -> String {
    let place = calendar(HOME);
    app.found(api, "PROPFIND", &place, 0, WHAT_CALENDARS)
        .await
        .of(&place)
        .text("sync-token")
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_unfinished_task_from_an_earlier_day_is_shown_today_and_keeps_its_date(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    let file = file_of_plants(&api, &app).await;
    assert!(file.contains(&starts_on(today())), "{file}");
    assert_eq!(
        plants(&api).await["due"],
        at("2026-12-01", Some("08:30:00"))
    );
    let everything = app
        .found(&api, "REPORT", &calendar(HOME), 1, EVERY_EVENT)
        .await;
    let listed = everything.of(&entry(HOME, PLANTS)).text("calendar-data");
    assert_eq!(listed, file);

    show_overdue_today(&api, ALLAN, false).await;
    let file = file_of_plants(&api, &app).await;
    assert!(file.contains("DTSTART:20261201T073000Z\r\n"), "{file}");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_task_due_today_or_later_stays_where_it_is(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    let mut seen = at("2026-12-01", Some("08:30:00"));
    for (action, day) in [(20, today()), (21, today().tomorrow().unwrap())] {
        let date = day.to_string();
        api.must(ALLAN, action, due(PLANTS, seen, &date, None))
            .await;
        seen = at(&date, None);
        let file = file_of_plants(&api, &app).await;
        assert!(file.contains(&starts_on(day)), "{file}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn renaming_an_overdue_event_does_not_move_the_due_date(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    let place = entry(HOME, PLANTS);
    let file = file_of_plants(&api, &app).await;
    let renamed = file.replace("Water plants", "Water the ferns");
    let saved = app.save(&api, &place, None, &renamed).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let task = plants(&api).await;
    assert_eq!(task["title"], "Water the ferns");
    assert_eq!(task["due"], at("2026-12-01", Some("08:30:00")));

    let tomorrow = today().tomorrow().unwrap();
    let moved = renamed.replace(&starts_on(today()), &starts_on(tomorrow));
    let saved = app.save(&api, &place, None, &moved).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    assert_eq!(plants(&api).await["due"], at(&tomorrow.to_string(), None));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_hears_of_overdue_tasks_on_a_new_day_and_only_once(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    let far = json!({"date": "2099-01-01", "time": null, "zone": COPENHAGEN});
    api.must(ALLAN, 20, create_task(HOME, 0x201, "Later")).await;
    let later = json!({
        "type": "set_due", "task": uuid(0x201), "applies_to": "this_occurrence",
        "due": {"seen": null, "to": far},
    });
    api.must(ALLAN, 21, later).await;
    let token = token_of_home(&api, &app).await;
    assert_eq!(token, token_of_home(&api, &app).await);

    let start = format!("urn:sysler:2:{}:", uuid(HOME));
    let rest = token.strip_prefix(&start).unwrap();
    let (midnight, sequence) = rest.split_once(':').unwrap();
    let midnight: i64 = midnight.parse().unwrap();
    let from_yesterday = format!("{start}{}:{sequence}", midnight - A_DAY);
    let from_before_it_was_overdue = format!("{start}0:{sequence}");
    for old in [&from_yesterday, &from_before_it_was_overdue] {
        let changed = app
            .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(old))
            .await;
        assert_eq!(changed.hrefs(), [entry(HOME, PLANTS)], "{old}");
        assert_eq!(changed.sync_token(), token);
    }
    let nothing_new = app
        .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(&token))
        .await;
    assert!(nothing_new.hrefs().is_empty());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_hears_when_the_person_changes_where_overdue_tasks_are_shown(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    for is_shown_today in [false, true] {
        let token = token_of_home(&api, &app).await;
        show_overdue_today(&api, ALLAN, is_shown_today).await;
        assert_ne!(token, token_of_home(&api, &app).await);
        let changed = app
            .found(&api, "REPORT", &calendar(HOME), 0, &changes_after(&token))
            .await;
        assert_eq!(changed.hrefs(), [entry(HOME, PLANTS)]);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn where_overdue_tasks_are_shown_is_up_to_each_person(pool: PgPool) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    show_overdue_today(&api, PARTNER, false).await;
    let file = file_of_plants(&api, &app).await;
    assert!(file.contains(&starts_on(today())), "{file}");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_that_still_has_the_file_from_an_earlier_day_does_not_move_the_due_date(
    pool: PgPool,
) {
    let (api, app) = home_with_an_overdue_task(pool).await;
    let place = entry(HOME, PLANTS);
    let file = file_of_plants(&api, &app).await;
    let yesterday = today().yesterday().unwrap();
    let real_start = "DTSTART:20261201T073000Z\r\n";
    for (start, title) in [
        (starts_on(yesterday), "Water the ferns"),
        (real_start.to_owned(), "Water the roses"),
    ] {
        let from_before = file
            .replace("Water plants", title)
            .replace(&starts_on(today()), &start);
        let saved = app.save(&api, &place, None, &from_before).await;
        assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
        let task = plants(&api).await;
        assert_eq!(task["title"], title);
        assert_eq!(task["due"], at("2026-12-01", Some("08:30:00")));
    }
}
