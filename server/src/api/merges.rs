//! Merging accounts that belong to one person. For administrators only.

use axum::Router;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use serde::{Deserialize, Serialize};

use super::extract::{Admin, Id, Json};
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Player, Pool, User};
use crate::services::merging::{self, Plan, Side};
use crate::store::{merges, users};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/{id}/merge-plan", get(plan))
        .route("/users/{id}/merges", post(merge))
        .route("/users/{id}/merges/latest", get(latest))
        .route("/users/{id}/merges/{merge_id}", delete(undo))
}

#[derive(Deserialize)]
pub struct Other {
    /// The id of the account to merge with.
    with: i64,
}

#[derive(Serialize)]
pub struct PlanView {
    kept: SideView,
    removed: SideView,
    username: String,
    can_swap: bool,
}

#[derive(Serialize)]
struct SideView {
    id: i64,
    username: String,
    admin: bool,
    active: bool,
    seasons: Vec<SeasonView>,
}

#[derive(Serialize)]
struct SeasonView {
    pool: Pool,
    username: String,
    has_bets: bool,
}

impl From<Side> for SideView {
    fn from(Side { user, seasons }: Side) -> Self {
        let seasons = seasons.into_iter().map(|season| SeasonView {
            pool: season.pool,
            username: season.username,
            has_bets: season.has_bets,
        });
        Self {
            id: user.id,
            username: user.username,
            admin: user.admin,
            active: user.password_digest.is_some(),
            seasons: seasons.collect(),
        }
    }
}

async fn plan(
    State(app): State<AppState>,
    _: Admin,
    Id(id): Id,
    Query(other): Query<Other>,
) -> ApiResult<Json<PlanView>> {
    let Plan { kept, removed, username, can_swap } = merging::plan(&app.db.lock(), id, other.with)?;
    Ok(Json(PlanView { kept: kept.into(), removed: removed.into(), username, can_swap }))
}

#[derive(Deserialize)]
pub struct MergeRequest {
    /// The id of the account to merge into the one in the path.
    removed: i64,
}

async fn merge(
    State(app): State<AppState>,
    Admin(admin): Admin,
    Id(id): Id,
    Json(request): Json<MergeRequest>,
) -> ApiResult<Json<Player>> {
    let user = merging::merge(&mut app.db.lock(), id, request.removed)?;
    tracing::info!(admin = admin.id, kept = id, removed = request.removed, "merged accounts");
    Ok(Json(player(user)))
}

#[derive(Serialize)]
pub struct MergeView {
    id: i64,
    /// The usernames from before the merge.
    kept_username: String,
    removed_username: String,
}

/// The merge that can be undone, if any.
async fn latest(
    State(app): State<AppState>,
    _: Admin,
    Id(id): Id,
) -> ApiResult<Json<Option<MergeView>>> {
    let conn = app.db.lock();
    users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    Ok(Json(merges::latest(&conn, id)?.map(|merge| MergeView {
        id: merge.id,
        kept_username: merge.kept_username,
        removed_username: merge.removed_username,
    })))
}

async fn undo(
    State(app): State<AppState>,
    Admin(admin): Admin,
    path: Result<Path<(i64, i64)>, PathRejection>,
) -> ApiResult<Json<Player>> {
    let Path((id, merge_id)) = path.map_err(|_| ApiError::NotFound)?;
    let restored = merging::undo(&mut app.db.lock(), id, merge_id)?;
    tracing::info!(admin = admin.id, kept = id, restored = restored.id, "separated accounts");
    Ok(Json(player(restored)))
}

fn player(user: User) -> Player {
    Player { id: user.id, username: user.username }
}
