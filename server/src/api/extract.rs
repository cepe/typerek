use axum::extract::{FromRequest, FromRequestParts, OptionalFromRequestParts, Path, Query};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::ApiError;
use crate::app::AppState;
use crate::domain::{Pool, User};
use crate::store::{pools, users};

/// A JSON body, in either direction. Invalid requests are reported in the API's error
/// format.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct Json<T>(pub T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

/// The signed-in user; rejects requests without a valid bearer token.
pub struct CurrentUser(pub User);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|header| header.to_str().ok()?.strip_prefix("Bearer "))
            .ok_or(ApiError::Unauthorized)?;
        app.tokens
            .verify_access(token, |id| users::find(&app.db.lock(), id))?
            .map(Self)
            .ok_or(ApiError::Unauthorized)
    }
}

/// The signed-in user, who must be an administrator.
pub struct Admin(pub User);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, app).await?;
        if user.admin { Ok(Self(user)) } else { Err(ApiError::Forbidden) }
    }
}

/// The pool the request is about: the one given as `?pool=ID`, or the newest.
pub struct InPool(pub Pool);

#[derive(Deserialize)]
struct PoolQuery {
    pool: Option<i64>,
}

impl FromRequestParts<AppState> for InPool {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        <Self as OptionalFromRequestParts<AppState>>::from_request_parts(parts, app)
            .await?
            .ok_or(ApiError::NotFound)
    }
}

/// `None` means that there are no pools yet.
impl OptionalFromRequestParts<AppState> for InPool {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &AppState,
    ) -> Result<Option<Self>, ApiError> {
        let Query(query) =
            Query::<PoolQuery>::try_from_uri(&parts.uri).map_err(|_| ApiError::NotFound)?;
        let conn = app.db.lock();
        let pool = match query.pool {
            Some(id) => Some(pools::find(&conn, id)?.ok_or(ApiError::NotFound)?),
            None => pools::newest(&conn)?,
        };
        Ok(pool.map(Self))
    }
}

/// The `{id}` path segment; anything but a number is simply not found.
pub struct Id(pub i64);

impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        <Path<i64> as FromRequestParts<S>>::from_request_parts(parts, state)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_| ApiError::NotFound)
    }
}
