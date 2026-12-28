use std::collections::BTreeSet;

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, patch, post},
};
use domain::{
    Action, ActionId, CalendarId, Due, LabelId, Outcome, Priority, Project, ProjectId, Refusal,
    RepeatRule, Submission, Task, TaskChange, TaskId, Title, UserId, Zone, quick_add,
};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, OpenApi, ToSchema};

use crate::{
    auth::{Authenticator, SignIn},
    calendar_link::CalendarKey,
    calendars::{CalendarChange, CalendarView, Calendars, EventList, NewCalendar},
    error::{ApiError, ErrorBody},
    events::Period,
    identity::{CalendarUser, Reader, Viewer, Writer},
    mcp::{self, Tools},
    ntfy::Ntfy,
    store::{Person, Store, StoreError},
};

pub const LARGEST_REQUEST: usize = 1024 * 1024;
const MOST_SEARCH_RESULTS: usize = 100;

#[derive(OpenApi)]
#[openapi(
    info(title = "Sysler", description = "A planner for a household"),
    paths(
        submit_action,
        list_projects,
        list_tasks,
        sync_project,
        read_task,
        search,
        read_me,
        read_reminder_channel,
        list_people,
        list_calendars,
        add_calendar,
        change_calendar,
        remove_calendar,
        list_events,
        show_today,
        read_quick_add,
        download
    )
)]
struct Documentation;

pub fn api_description() -> serde_json::Result<String> {
    let mut description = Documentation::openapi().to_pretty_json()?;
    description.push('\n');
    Ok(description)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewAction {
    id: ActionId,
    action: Action,
}

#[derive(Serialize, ToSchema)]
struct ProjectSummary {
    #[serde(flatten)]
    project: Project,
    sequence: i64,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct SyncFrom {
    #[param(minimum = 0)]
    after: Option<i64>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct Search {
    q: String,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct EventQuery {
    #[param(value_type = String, format = Date)]
    from: Date,
    #[param(value_type = String, format = Date)]
    to: Date,
    zone: Zone,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct TodayQuery {
    zone: Zone,
    #[param(value_type = Option<String>, format = Date)]
    date: Option<Date>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct QuickAdd {
    #[schema(example = "take out bins every monday 8:00 #home")]
    text: Title,
    zone: Zone,
    project: Option<ProjectId>,
}

#[derive(Serialize, ToSchema)]
struct QuickAddReply {
    title: Title,
    due: Option<Due>,
    repeat: Option<RepeatRule>,
    priority: Option<Priority>,
    labels: Vec<ProposedLabel>,
    understood: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct ProposedLabel {
    name: Title,
    id: Option<LabelId>,
}

#[derive(Serialize, ToSchema)]
struct Download {
    #[schema(value_type = String, format = DateTime)]
    exported_at: Timestamp,
    people: Vec<Person>,
    projects: Vec<Project>,
    tasks: Vec<Task>,
    history: Vec<PastChange>,
    calendars: Option<Vec<CalendarView>>,
}

#[derive(Serialize, ToSchema)]
struct PastChange {
    action: ActionId,
    #[schema(value_type = String, format = DateTime)]
    at: Timestamp,
    by: UserId,
    change: TaskChange,
}

#[derive(Serialize, ToSchema)]
struct Today {
    #[schema(value_type = String, format = Date)]
    date: Date,
    overdue: Vec<Task>,
    due: Vec<Task>,
    calendar_events: Option<EventList>,
}

#[derive(Serialize, ToSchema)]
struct ProjectSync {
    sequence: i64,
    is_snapshot: bool,
    project: Project,
    tasks: Vec<Task>,
    removed: Vec<TaskId>,
}

#[derive(Serialize, ToSchema)]
pub struct ReminderChannel {
    ntfy: Option<NtfyTopic>,
}

#[derive(Serialize, ToSchema)]
struct NtfyTopic {
    #[schema(example = "https://ntfy.sh/")]
    server: String,
    topic: String,
}

impl ReminderChannel {
    pub async fn of(user: UserId, store: &Store, ntfy: Option<&Ntfy>) -> Result<Self, StoreError> {
        let Some(ntfy) = ntfy else {
            return Ok(Self { ntfy: None });
        };
        Ok(Self {
            ntfy: Some(NtfyTopic {
                server: ntfy.server().to_owned(),
                topic: store.topic_of(user).await?,
            }),
        })
    }
}

#[derive(Clone)]
struct AppState {
    calendars: Calendars,
    ntfy: Option<Ntfy>,
    store: Store,
    authenticator: Authenticator,
}

impl FromRef<AppState> for Store {
    fn from_ref(state: &AppState) -> Self {
        state.store.clone()
    }
}

impl FromRef<AppState> for Calendars {
    fn from_ref(state: &AppState) -> Self {
        state.calendars.clone()
    }
}

impl FromRef<AppState> for Option<Ntfy> {
    fn from_ref(state: &AppState) -> Self {
        state.ntfy.clone()
    }
}

impl FromRef<AppState> for Authenticator {
    fn from_ref(state: &AppState) -> Self {
        state.authenticator.clone()
    }
}

pub fn router(
    pool: PgPool,
    sign_in: SignIn,
    ntfy: Option<Ntfy>,
    calendar_key: CalendarKey,
) -> Router {
    let calendars = Calendars::new(pool.clone(), calendar_key);
    let store = Store::new(pool);
    let tools = Tools {
        store: store.clone(),
        calendars: calendars.clone(),
        ntfy: ntfy.clone(),
    };
    let mcp = mcp::routes(tools, sign_in.mcp, sign_in.mcp_url);
    Router::new()
        .route("/v1/actions", post(submit_action))
        .route("/v1/projects", get(list_projects))
        .route("/v1/projects/{project}/tasks", get(list_tasks))
        .route("/v1/projects/{project}/sync", get(sync_project))
        .route("/v1/tasks/{task}", get(read_task))
        .route(
            "/openapi.json",
            get(async || Json(Documentation::openapi())),
        )
        .route("/v1/search", get(search))
        .route("/v1/me", get(read_me))
        .route("/v1/me/reminders", get(read_reminder_channel))
        .route("/v1/people", get(list_people))
        .route("/v1/calendars", get(list_calendars).post(add_calendar))
        .route(
            "/v1/calendars/{calendar}",
            patch(change_calendar).delete(remove_calendar),
        )
        .route("/v1/events", get(list_events))
        .route("/v1/today", get(show_today))
        .route("/v1/export", get(download))
        .route("/v1/quick-add", post(read_quick_add))
        .route("/healthz", get(async || "ok"))
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .with_state(AppState {
            calendars,
            ntfy,
            store,
            authenticator: sign_in.web,
        })
        .merge(mcp)
}

#[utoipa::path(
    post, path = "/v1/actions", request_body = NewAction,
    responses(
        (status = 200, body = Outcome),
        (status = "4XX", body = ErrorBody),
        (status = "5XX", body = ErrorBody),
    )
)]
async fn submit_action(
    State(store): State<Store>,
    Writer(caller): Writer,
    body: Result<Json<NewAction>, JsonRejection>,
) -> Result<Json<Outcome>, ApiError> {
    let Json(NewAction { id, action }) = body?;
    caller.check_may_submit(&action)?;
    let submission = Submission {
        id,
        actor: caller.user,
        at: Timestamp::now(),
        action,
    };
    Ok(Json(store.submit(submission).await?))
}

#[utoipa::path(
    get, path = "/v1/projects",
    responses((status = 200, body = Vec<ProjectSummary>), (status = "4XX", body = ErrorBody))
)]
async fn list_projects(
    State(store): State<Store>,
    Reader(viewer): Reader,
) -> Result<Json<Vec<ProjectSummary>>, ApiError> {
    let (state, sequences) = store.projects_of(viewer).await?;
    let summaries = state
        .viewed_by(viewer)
        .projects()
        .map(|project| ProjectSummary {
            project: project.clone(),
            sequence: sequences.get(&project.id).copied().unwrap_or_default(),
        });
    Ok(Json(summaries.collect()))
}

#[utoipa::path(
    get, path = "/v1/projects/{project}/tasks", params(("project" = ProjectId, Path)),
    responses((status = 200, body = Vec<Task>), (status = "4XX", body = ErrorBody))
)]
async fn list_tasks(
    State(store): State<Store>,
    Reader(viewer): Reader,
    project: Result<Path<ProjectId>, PathRejection>,
) -> Result<Json<Vec<Task>>, ApiError> {
    let Path(project) = project?;
    let state = store.project_with_tasks(project).await?;
    let view = state.viewed_by(viewer);
    if view.project(project).is_none() {
        return Err(ApiError::Refused(Refusal::NotFound));
    }
    Ok(Json(view.tasks().cloned().collect()))
}

#[utoipa::path(
    get, path = "/v1/projects/{project}/sync",
    params(("project" = ProjectId, Path), SyncFrom),
    responses((status = 200, body = ProjectSync), (status = "4XX", body = ErrorBody))
)]
async fn sync_project(
    State(store): State<Store>,
    Reader(viewer): Reader,
    project: Result<Path<ProjectId>, PathRejection>,
    from: Result<Query<SyncFrom>, QueryRejection>,
) -> Result<Json<ProjectSync>, ApiError> {
    let Path(id) = project?;
    let Query(from) = from?;
    let changes = store.changes_since(id, from.after).await?;
    let state = changes.state.without_expired_trash(Timestamp::now());
    let view = state.viewed_by(viewer);
    let project = view
        .project(id)
        .cloned()
        .ok_or(ApiError::Refused(Refusal::NotFound))?;
    let tasks: Vec<Task> = view.tasks().chain(view.trash()).cloned().collect();
    let mut removed = changes.changed;
    for task in &tasks {
        removed.remove(&task.id);
    }
    Ok(Json(ProjectSync {
        sequence: changes.sequence,
        is_snapshot: changes.is_snapshot,
        project,
        tasks,
        removed: removed.into_iter().collect(),
    }))
}

#[utoipa::path(
    get, path = "/v1/tasks/{task}", params(("task" = TaskId, Path)),
    responses((status = 200, body = Task), (status = "4XX", body = ErrorBody))
)]
async fn read_task(
    State(store): State<Store>,
    Reader(viewer): Reader,
    task: Result<Path<TaskId>, PathRejection>,
) -> Result<Json<Task>, ApiError> {
    let Path(id) = task?;
    let state = store.task_with_project(id).await?;
    let state = state.without_expired_trash(Timestamp::now());
    let task = state.viewed_by(viewer).task(id).cloned();
    task.map(Json).ok_or(ApiError::Refused(Refusal::NotFound))
}

#[utoipa::path(
    get, path = "/v1/search", params(Search),
    responses((status = 200, body = Vec<Task>), (status = "4XX", body = ErrorBody))
)]
async fn search(
    State(store): State<Store>,
    Reader(viewer): Reader,
    query: Result<Query<Search>, QueryRejection>,
) -> Result<Json<Vec<Task>>, ApiError> {
    let Query(Search { q }) = query?;
    let state = store.everything_for(viewer).await?;
    let found = state.viewed_by(viewer).search(&q);
    let first = found.into_iter().take(MOST_SEARCH_RESULTS).cloned();
    Ok(Json(first.collect()))
}

#[utoipa::path(
    get, path = "/v1/me",
    responses((status = 200, body = Person), (status = "4XX", body = ErrorBody))
)]
async fn read_me(
    State(store): State<Store>,
    Reader(viewer): Reader,
) -> Result<Json<Person>, ApiError> {
    let people = store.people().await?;
    let me = people.into_iter().find(|person| person.id == viewer);
    me.map(Json).ok_or(ApiError::Refused(Refusal::NotFound))
}

#[utoipa::path(
    get, path = "/v1/me/reminders",
    responses((status = 200, body = ReminderChannel), (status = "4XX", body = ErrorBody))
)]
async fn read_reminder_channel(
    State(store): State<Store>,
    State(ntfy): State<Option<Ntfy>>,
    Reader(viewer): Reader,
) -> Result<Json<ReminderChannel>, ApiError> {
    Ok(Json(
        ReminderChannel::of(viewer, &store, ntfy.as_ref()).await?,
    ))
}

#[utoipa::path(
    get, path = "/v1/people",
    responses((status = 200, body = Vec<Person>), (status = "4XX", body = ErrorBody))
)]
async fn list_people(
    State(store): State<Store>,
    Reader(_): Reader,
) -> Result<Json<Vec<Person>>, ApiError> {
    Ok(Json(store.people().await?))
}

#[utoipa::path(
    get, path = "/v1/calendars",
    responses((status = 200, body = Vec<CalendarView>), (status = "4XX", body = ErrorBody))
)]
async fn list_calendars(
    State(calendars): State<Calendars>,
    caller: CalendarUser,
) -> Result<Json<Vec<CalendarView>>, ApiError> {
    Ok(Json(calendars.visible_to(&caller).await?))
}

#[utoipa::path(
    post, path = "/v1/calendars", request_body = NewCalendar,
    responses((status = 200, body = CalendarView), (status = "4XX", body = ErrorBody))
)]
async fn add_calendar(
    State(calendars): State<Calendars>,
    caller: CalendarUser,
    body: Result<Json<NewCalendar>, JsonRejection>,
) -> Result<Json<CalendarView>, ApiError> {
    let Json(new) = body?;
    Ok(Json(calendars.add(&caller, new).await?))
}

#[utoipa::path(
    patch, path = "/v1/calendars/{calendar}", params(("calendar" = CalendarId, Path)),
    request_body = CalendarChange,
    responses((status = 200, body = CalendarView), (status = "4XX", body = ErrorBody))
)]
async fn change_calendar(
    State(calendars): State<Calendars>,
    caller: CalendarUser,
    calendar: Result<Path<CalendarId>, PathRejection>,
    body: Result<Json<CalendarChange>, JsonRejection>,
) -> Result<Json<CalendarView>, ApiError> {
    let (Path(id), Json(change)) = (calendar?, body?);
    Ok(Json(calendars.change(&caller, id, change).await?))
}

#[utoipa::path(
    delete, path = "/v1/calendars/{calendar}", params(("calendar" = CalendarId, Path)),
    responses((status = 204), (status = "4XX", body = ErrorBody))
)]
async fn remove_calendar(
    State(calendars): State<Calendars>,
    caller: CalendarUser,
    calendar: Result<Path<CalendarId>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = calendar?;
    calendars.remove(&caller, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/v1/events", params(EventQuery),
    responses((status = 200, body = EventList), (status = "4XX", body = ErrorBody))
)]
async fn list_events(
    State(calendars): State<Calendars>,
    caller: CalendarUser,
    query: Result<Query<EventQuery>, QueryRejection>,
) -> Result<Json<EventList>, ApiError> {
    let Query(EventQuery { from, to, zone }) = query?;
    let period = Period::new(from, to, zone)?;
    Ok(Json(calendars.events(&caller, period).await?))
}

#[utoipa::path(
    get, path = "/v1/today", params(TodayQuery),
    responses((status = 200, body = Today), (status = "4XX", body = ErrorBody))
)]
async fn show_today(
    State(store): State<Store>,
    State(calendars): State<Calendars>,
    Viewer(caller): Viewer,
    query: Result<Query<TodayQuery>, QueryRejection>,
) -> Result<Json<Today>, ApiError> {
    let Query(TodayQuery { zone, date }) = query?;
    let date = date.unwrap_or_else(|| zone.date_at(Timestamp::now()));
    let state = store.everything_for(caller.user).await?;
    let tasks = state.viewed_by(caller.user).due_on(date, &zone);
    Ok(Json(Today {
        date,
        overdue: tasks.overdue.into_iter().cloned().collect(),
        due: tasks.due.into_iter().cloned().collect(),
        calendar_events: calendars.events_if_allowed(&caller, date, zone).await?,
    }))
}

#[utoipa::path(
    post, path = "/v1/quick-add", request_body = QuickAdd,
    responses((status = 200, body = QuickAddReply), (status = "4XX", body = ErrorBody))
)]
async fn read_quick_add(
    State(store): State<Store>,
    Reader(viewer): Reader,
    body: Result<Json<QuickAdd>, JsonRejection>,
) -> Result<Json<QuickAddReply>, ApiError> {
    let Json(QuickAdd {
        text,
        zone,
        project,
    }) = body?;
    let state = store.everything_for(viewer).await?;
    let project = match project {
        Some(id) => {
            let project = state.viewed_by(viewer).project(id);
            Some(project.ok_or(ApiError::Refused(Refusal::NotFound))?)
        }
        None => None,
    };
    let now = zone.rules().to_datetime(Timestamp::now());
    let proposal = quick_add(&text, now, &zone);
    let labels = proposal.labels.into_iter();
    Ok(Json(QuickAddReply {
        title: proposal.title,
        due: proposal.due,
        repeat: proposal.repeat,
        priority: proposal.priority,
        labels: labels
            .map(|name| ProposedLabel {
                id: project.and_then(|project| project.board.label_named(&name)),
                name,
            })
            .collect(),
        understood: proposal.understood,
    }))
}

#[utoipa::path(
    get, path = "/v1/export",
    responses((status = 200, body = Download), (status = "4XX", body = ErrorBody))
)]
async fn download(
    State(store): State<Store>,
    State(calendars): State<Calendars>,
    Viewer(caller): Viewer,
) -> Result<Json<Download>, ApiError> {
    let now = Timestamp::now();
    let state = store.everything_with_history_for(caller.user).await?;
    let state = state.without_expired_trash(now);
    let view = state.viewed_by(caller.user);
    let tasks: Vec<_> = view.tasks().chain(view.trash()).cloned().collect();
    let history = tasks.iter().flat_map(|task| view.history(task.id));
    let members: BTreeSet<_> = view
        .projects()
        .flat_map(|project| project.members().map(|(user, _)| user))
        .chain([caller.user])
        .collect();
    let calendars = match caller.calendar_user() {
        Ok(user) => {
            let mut visible = calendars.visible_to(&user).await?;
            visible.retain(|calendar| calendar.is_owned_by(caller.user));
            Some(visible)
        }
        Err(_) => None,
    };
    let mut people = store.people().await?;
    people.retain(|person| members.contains(&person.id));
    Ok(Json(Download {
        exported_at: now,
        people,
        projects: view.projects().cloned().collect(),
        history: history
            .map(|entry| PastChange {
                action: entry.submission.id,
                at: entry.submission.at,
                by: entry.submission.actor,
                change: entry.change.clone(),
            })
            .collect(),
        tasks,
        calendars,
    }))
}
