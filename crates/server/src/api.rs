use std::collections::BTreeSet;

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS},
    },
    response::IntoResponse,
    routing::{delete, get, patch, post, put},
};
use domain::{
    Action, ActionId, CalendarId, DeviceId, Outcome, Project, ProjectId, QuickAddReply, Refusal,
    Submission, Task, TaskChange, TaskId, Title, UserId, Zone, quick_add,
};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, OpenApi, ToSchema};

use crate::{
    app_passwords::{
        AppPasswordId, AppPasswordView, AppPasswords, MadeAppPassword, NewAppPassword,
    },
    auth::{Authenticator, SignIn},
    calendar_link::CalendarKey,
    calendars::{CalendarChange, CalendarView, Calendars, EventList, NewCalendar},
    dav,
    error::{ApiError, ErrorBody},
    events::Period,
    identity::{CalendarUser, Reader, Viewer, Writer},
    language::Language,
    mcp::{self, Tools},
    person_name::PersonName,
    picture::PictureId,
    push::NewDevice,
    reminder_channels::{
        AddedDevice, Channels, ReminderChannels, ReminderChannelsChange, ReminderChannelsView,
    },
    store::{Me, Person, Preferences, Store},
    theme::Theme,
};

pub const LARGEST_REQUEST: usize = 1024 * 1024;
const A_PICTURE_NEVER_CHANGES: &str = "private, max-age=31536000, immutable";
const MOST_SEARCH_RESULTS: usize = 100;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Sysler",
        description = "A planner for your own tasks and the ones you share"
    ),
    paths(
        submit_action,
        list_projects,
        list_tasks,
        sync_project,
        read_task,
        search,
        read_me,
        change_me,
        pick_name,
        read_reminder_channels,
        change_reminder_channels,
        add_device,
        remove_device,
        list_people,
        show_picture,
        list_calendars,
        add_calendar,
        change_calendar,
        remove_calendar,
        list_app_passwords,
        make_app_password,
        remove_app_password,
        list_app_projects,
        change_app_project,
        read_app_settings,
        change_app_settings,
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

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct MyChoices {
    #[serde(default, deserialize_with = "given")]
    #[schema(value_type = Option<Theme>)]
    theme: Option<Option<Theme>>,
    #[serde(default, deserialize_with = "given")]
    #[schema(value_type = Option<Language>)]
    language: Option<Option<Language>>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NameChoice {
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required)]
    name: Option<PersonName>,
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
struct AppProject {
    project: ProjectId,
    is_shown: bool,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct AppSettings {
    overdue_is_shown_today: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct AppProjectChoice {
    is_shown: bool,
}

#[derive(Clone)]
struct AppState {
    app_passwords: AppPasswords,
    calendars: Calendars,
    reminder_channels: ReminderChannels,
    store: Store,
    authenticator: Authenticator,
}

impl FromRef<AppState> for AppPasswords {
    fn from_ref(state: &AppState) -> Self {
        state.app_passwords.clone()
    }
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

impl FromRef<AppState> for ReminderChannels {
    fn from_ref(state: &AppState) -> Self {
        state.reminder_channels.clone()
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
    channels: Channels,
    calendar_key: CalendarKey,
) -> Router {
    let calendars = Calendars::new(pool.clone(), calendar_key);
    let app_passwords = AppPasswords::new(pool.clone());
    let store = Store::new(pool);
    let dav_store = store.clone();
    let reminder_channels = ReminderChannels::new(store.clone(), channels);
    let tools = Tools {
        store: store.clone(),
        calendars: calendars.clone(),
        reminder_channels: reminder_channels.clone(),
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
        .route("/v1/me", get(read_me).patch(change_me))
        .route("/v1/me/name", put(pick_name))
        .route(
            "/v1/me/reminders",
            get(read_reminder_channels).patch(change_reminder_channels),
        )
        .route("/v1/me/devices", put(add_device))
        .route("/v1/me/devices/{device}", delete(remove_device))
        .route("/v1/people", get(list_people))
        .route("/v1/pictures/{picture}", get(show_picture))
        .route("/v1/calendars", get(list_calendars).post(add_calendar))
        .route(
            "/v1/calendars/{calendar}",
            patch(change_calendar).delete(remove_calendar),
        )
        .route(
            "/v1/app-passwords",
            get(list_app_passwords).post(make_app_password),
        )
        .route("/v1/app-passwords/{app}", delete(remove_app_password))
        .route(
            "/v1/app-settings",
            get(read_app_settings).put(change_app_settings),
        )
        .route("/v1/app-projects", get(list_app_projects))
        .route("/v1/app-projects/{project}", put(change_app_project))
        .route("/v1/events", get(list_events))
        .route("/v1/today", get(show_today))
        .route("/v1/export", get(download))
        .route("/v1/quick-add", post(read_quick_add))
        .route("/healthz", get(async || "ok"))
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .with_state(AppState {
            app_passwords: app_passwords.clone(),
            calendars,
            reminder_channels,
            store,
            authenticator: sign_in.web,
        })
        .merge(mcp)
        .merge(dav::routes(app_passwords, dav_store))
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

fn given<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[utoipa::path(
    get, path = "/v1/me",
    responses((status = 200, body = Me), (status = "4XX", body = ErrorBody))
)]
async fn read_me(State(store): State<Store>, Reader(viewer): Reader) -> Result<Json<Me>, ApiError> {
    Ok(Json(store.me(viewer).await?))
}

#[utoipa::path(
    patch, path = "/v1/me", request_body = MyChoices,
    responses((status = 200, body = Me), (status = "4XX", body = ErrorBody))
)]
async fn change_me(
    State(store): State<Store>,
    Writer(caller): Writer,
    body: Result<Json<MyChoices>, JsonRejection>,
) -> Result<Json<Me>, ApiError> {
    caller.check_may_write()?;
    let Json(MyChoices { theme, language }) = body?;
    if theme.is_none() && language.is_none() {
        return Err(ApiError::invalid("say which theme or language you want"));
    }
    let wanted = Preferences { theme, language };
    store.prefer(caller.user, &wanted).await?;
    Ok(Json(store.me(caller.user).await?))
}

#[utoipa::path(
    put, path = "/v1/me/name", request_body = NameChoice,
    responses((status = 200, body = Me), (status = "4XX", body = ErrorBody))
)]
async fn pick_name(
    State(store): State<Store>,
    Writer(caller): Writer,
    body: Result<Json<NameChoice>, JsonRejection>,
) -> Result<Json<Me>, ApiError> {
    caller.check_may_write()?;
    let Json(NameChoice { name }) = body?;
    store.pick_name(caller.user, name.as_ref()).await?;
    Ok(Json(store.me(caller.user).await?))
}

#[utoipa::path(
    get, path = "/v1/me/reminders",
    responses((status = 200, body = ReminderChannelsView), (status = "4XX", body = ErrorBody))
)]
async fn read_reminder_channels(
    State(channels): State<ReminderChannels>,
    Viewer(caller): Viewer,
) -> Result<Json<ReminderChannelsView>, ApiError> {
    Ok(Json(channels.of(&caller).await?))
}

#[utoipa::path(
    patch, path = "/v1/me/reminders", request_body = ReminderChannelsChange,
    responses((status = 200, body = ReminderChannelsView), (status = "4XX", body = ErrorBody))
)]
async fn change_reminder_channels(
    State(channels): State<ReminderChannels>,
    Writer(caller): Writer,
    body: Result<Json<ReminderChannelsChange>, JsonRejection>,
) -> Result<Json<ReminderChannelsView>, ApiError> {
    let Json(change) = body?;
    Ok(Json(channels.change(&caller, &change).await?))
}

#[utoipa::path(
    put, path = "/v1/me/devices", request_body = NewDevice,
    responses((status = 200, body = AddedDevice), (status = "4XX", body = ErrorBody))
)]
async fn add_device(
    State(channels): State<ReminderChannels>,
    Writer(caller): Writer,
    body: Result<Json<NewDevice>, JsonRejection>,
) -> Result<Json<AddedDevice>, ApiError> {
    let Json(device) = body?;
    Ok(Json(channels.add_device(&caller, &device).await?))
}

#[utoipa::path(
    delete, path = "/v1/me/devices/{device}", params(("device" = DeviceId, Path)),
    responses((status = 204), (status = "4XX", body = ErrorBody))
)]
async fn remove_device(
    State(channels): State<ReminderChannels>,
    Writer(caller): Writer,
    device: Result<Path<DeviceId>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = device?;
    channels.remove_device(&caller, id).await?;
    Ok(StatusCode::NO_CONTENT)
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
    get, path = "/v1/pictures/{picture}",
    params(("picture" = PictureId, Path)),
    responses(
        (status = 200, body = Vec<u8>, content_type = "image/*"),
        (status = "4XX", body = ErrorBody)
    )
)]
async fn show_picture(
    State(store): State<Store>,
    Reader(_): Reader,
    path: Result<Path<PictureId>, PathRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Path(id) = path?;
    let picture = store
        .picture(id)
        .await?
        .ok_or(ApiError::Refused(Refusal::NotFound))?;
    let headers = [
        (CONTENT_TYPE, picture.kind().content_type()),
        (CACHE_CONTROL, A_PICTURE_NEVER_CHANGES),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, picture.into_bytes()))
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
    get, path = "/v1/app-passwords",
    responses((status = 200, body = Vec<AppPasswordView>), (status = "4XX", body = ErrorBody))
)]
async fn list_app_passwords(
    State(app_passwords): State<AppPasswords>,
    caller: CalendarUser,
) -> Result<Json<Vec<AppPasswordView>>, ApiError> {
    Ok(Json(app_passwords.of(caller.user).await?))
}

#[utoipa::path(
    post, path = "/v1/app-passwords", request_body = NewAppPassword,
    responses((status = 200, body = MadeAppPassword), (status = "4XX", body = ErrorBody))
)]
async fn make_app_password(
    State(app_passwords): State<AppPasswords>,
    Viewer(caller): Viewer,
    body: Result<Json<NewAppPassword>, JsonRejection>,
) -> Result<Json<MadeAppPassword>, ApiError> {
    caller.check_may_make_app_passwords()?;
    let Json(new) = body?;
    Ok(Json(app_passwords.make(caller.user, new).await?))
}

#[utoipa::path(
    delete, path = "/v1/app-passwords/{app}", params(("app" = AppPasswordId, Path)),
    responses((status = 204), (status = "4XX", body = ErrorBody))
)]
async fn remove_app_password(
    State(app_passwords): State<AppPasswords>,
    caller: CalendarUser,
    app: Result<Path<AppPasswordId>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(app) = app?;
    app_passwords.remove(caller.user, app).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/v1/app-settings",
    responses((status = 200, body = AppSettings), (status = "4XX", body = ErrorBody))
)]
async fn read_app_settings(
    State(store): State<Store>,
    caller: CalendarUser,
) -> Result<Json<AppSettings>, ApiError> {
    let keeps_its_date = store.overdue_keeps_its_date_in_apps(caller.user).await?;
    Ok(Json(AppSettings {
        overdue_is_shown_today: !keeps_its_date,
    }))
}

#[utoipa::path(
    put, path = "/v1/app-settings", request_body = AppSettings,
    responses((status = 200, body = AppSettings), (status = "4XX", body = ErrorBody))
)]
async fn change_app_settings(
    State(store): State<Store>,
    caller: CalendarUser,
    body: Result<Json<AppSettings>, JsonRejection>,
) -> Result<Json<AppSettings>, ApiError> {
    let Json(settings) = body?;
    store
        .keep_overdue_dates_in_apps(caller.user, !settings.overdue_is_shown_today)
        .await?;
    Ok(Json(settings))
}

#[utoipa::path(
    get, path = "/v1/app-projects",
    responses((status = 200, body = Vec<AppProject>), (status = "4XX", body = ErrorBody))
)]
async fn list_app_projects(
    State(store): State<Store>,
    caller: CalendarUser,
) -> Result<Json<Vec<AppProject>>, ApiError> {
    let (state, _) = store.projects_of(caller.user).await?;
    let left_out = store.left_out_of_apps(caller.user).await?;
    let view = state.viewed_by(caller.user);
    let projects = view.projects().filter(|project| !project.archived);
    Ok(Json(
        projects
            .map(|&Project { id, .. }| AppProject {
                project: id,
                is_shown: !left_out.contains(&id),
            })
            .collect(),
    ))
}

#[utoipa::path(
    put, path = "/v1/app-projects/{project}", params(("project" = ProjectId, Path)),
    request_body = AppProjectChoice,
    responses((status = 200, body = AppProject), (status = "4XX", body = ErrorBody))
)]
async fn change_app_project(
    State(store): State<Store>,
    caller: CalendarUser,
    project: Result<Path<ProjectId>, PathRejection>,
    body: Result<Json<AppProjectChoice>, JsonRejection>,
) -> Result<Json<AppProject>, ApiError> {
    let (Path(project), Json(AppProjectChoice { is_shown })) = (project?, body?);
    let (state, _) = store.projects_of(caller.user).await?;
    if state.viewed_by(caller.user).project(project).is_none() {
        return Err(ApiError::Refused(Refusal::NotFound));
    }
    store.show_in_apps(caller.user, project, is_shown).await?;
    Ok(Json(AppProject { project, is_shown }))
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
    let board = project.map(|project| &project.board);
    Ok(Json(quick_add(&text, now, &zone).for_board(board)))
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
