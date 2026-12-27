use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    routing::{get, post},
};
use domain::{Action, ActionId, Outcome, Project, ProjectId, Refusal, Submission, Task, TaskId};
use jiff::Timestamp;
use serde::Deserialize;
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};

use crate::{
    auth::Authenticator,
    error::{ApiError, ErrorBody},
    identity::{Reader, Writer},
    store::{Person, Store},
};

const LARGEST_REQUEST: usize = 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(title = "Sysler", description = "A planner for a household"),
    paths(
        submit_action,
        list_projects,
        list_tasks,
        read_task,
        read_me,
        list_people
    )
)]
struct Documentation;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewAction {
    id: ActionId,
    action: Action,
}

#[derive(Clone)]
struct AppState {
    store: Store,
    authenticator: Authenticator,
}

impl FromRef<AppState> for Store {
    fn from_ref(state: &AppState) -> Self {
        state.store.clone()
    }
}

impl FromRef<AppState> for Authenticator {
    fn from_ref(state: &AppState) -> Self {
        state.authenticator.clone()
    }
}

pub fn router(pool: PgPool, authenticator: Authenticator) -> Router {
    Router::new()
        .route("/v1/actions", post(submit_action))
        .route("/v1/projects", get(list_projects))
        .route("/v1/projects/{project}/tasks", get(list_tasks))
        .route("/v1/tasks/{task}", get(read_task))
        .route(
            "/openapi.json",
            get(async || Json(Documentation::openapi())),
        )
        .route("/v1/me", get(read_me))
        .route("/v1/people", get(list_people))
        .route("/healthz", get(async || "ok"))
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .with_state(AppState {
            store: Store::new(pool),
            authenticator,
        })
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
    Writer(actor): Writer,
    body: Result<Json<NewAction>, JsonRejection>,
) -> Result<Json<Outcome>, ApiError> {
    let Json(NewAction { id, action }) = body?;
    let submission = Submission {
        id,
        actor,
        at: Timestamp::now(),
        action,
    };
    Ok(Json(store.submit(submission).await?))
}

#[utoipa::path(
    get, path = "/v1/projects",
    responses((status = 200, body = Vec<Project>), (status = "4XX", body = ErrorBody))
)]
async fn list_projects(
    State(store): State<Store>,
    Reader(viewer): Reader,
) -> Result<Json<Vec<Project>>, ApiError> {
    let state = store.projects_of(viewer).await?;
    Ok(Json(state.viewed_by(viewer).projects().cloned().collect()))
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
    let task = state.viewed_by(viewer).task(id).cloned();
    task.map(Json).ok_or(ApiError::Refused(Refusal::NotFound))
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
    get, path = "/v1/people",
    responses((status = 200, body = Vec<Person>), (status = "4XX", body = ErrorBody))
)]
async fn list_people(
    State(store): State<Store>,
    Reader(_): Reader,
) -> Result<Json<Vec<Person>>, ApiError> {
    Ok(Json(store.people().await?))
}
