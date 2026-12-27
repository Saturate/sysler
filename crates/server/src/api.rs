use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, State,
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
    error::{ApiError, ErrorBody},
    identity::Caller,
    store::Store,
};

const LARGEST_REQUEST: usize = 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(title = "Sysler", description = "A planner for a household"),
    paths(submit_action, list_projects, list_tasks, read_task)
)]
struct Documentation;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewAction {
    id: ActionId,
    action: Action,
}

pub fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/v1/actions", post(submit_action))
        .route("/v1/projects", get(list_projects))
        .route("/v1/projects/{project}/tasks", get(list_tasks))
        .route("/v1/tasks/{task}", get(read_task))
        .route(
            "/openapi.json",
            get(async || Json(Documentation::openapi())),
        )
        .route("/healthz", get(async || "ok"))
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .with_state(Store::new(pool))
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
    Caller(actor): Caller,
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
    Caller(viewer): Caller,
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
    Caller(viewer): Caller,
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
    Caller(viewer): Caller,
    task: Result<Path<TaskId>, PathRejection>,
) -> Result<Json<Task>, ApiError> {
    let Path(id) = task?;
    let state = store.task_with_project(id).await?;
    let task = state.viewed_by(viewer).task(id).cloned();
    task.map(Json).ok_or(ApiError::Refused(Refusal::NotFound))
}
