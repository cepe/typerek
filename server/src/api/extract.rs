use std::net::{IpAddr, SocketAddr};

use anyhow::anyhow;
use axum::extract::{
    ConnectInfo, FromRequest, FromRequestParts, OptionalFromRequestParts, Path, Query,
};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::ApiError;
use crate::app::AppState;
use crate::domain::{Pool, User};
use crate::services::membership;
use crate::store::{pools, roles, users};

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

/// The address of the client, as seen through the reverse proxy.
pub struct ClientAddress(pub IpAddr);

impl FromRequestParts<AppState> for ClientAddress {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        let ConnectInfo(peer) = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .ok_or_else(|| anyhow!("the server does not know who it is connected to"))?;
        let peer = peer.ip().to_canonical();
        // Anyone can send the header. The proxy adds the address it sees at the end.
        let forwarded = (app.config.trust_forwarded_for || peer.is_loopback())
            .then(|| parts.headers.get_all("x-forwarded-for").iter().next_back())
            .flatten()
            .and_then(|header| header.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
        Ok(Self(forwarded.unwrap_or(peer)))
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

/// The pool the request is about: the one given as `?pool=ID`, or the newest. Only pools the
/// signed-in user may know about count; the others are not found.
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

/// `None` means that there are no such pools.
impl OptionalFromRequestParts<AppState> for InPool {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &AppState,
    ) -> Result<Option<Self>, ApiError> {
        let Query(query) =
            Query::<PoolQuery>::try_from_uri(&parts.uri).map_err(|_| ApiError::NotFound)?;
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, app).await?;
        let mut visible = pools::visible_to(&app.db.lock(), &user)?.into_iter();
        let pool = match query.pool {
            Some(id) => Some(visible.find(|pool| pool.id == id).ok_or(ApiError::NotFound)?),
            None => visible.next(),
        };
        Ok(pool.map(Self))
    }
}

/// A signed-in user who may invite people to the pool the request is about. Without any
/// pool only administrators may.
pub struct Inviter {
    pub user: User,
    pub pool: Option<Pool>,
}

impl FromRequestParts<AppState> for Inviter {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, app).await?;
        let pool =
            <InPool as OptionalFromRequestParts<AppState>>::from_request_parts(parts, app).await?;
        let pool = pool.map(|InPool(pool)| pool);
        let allowed = user.admin
            || match &pool {
                Some(pool) => membership::may_invite(&app.db.lock(), pool, &user)?,
                None => false,
            };
        if allowed { Ok(Self { user, pool }) } else { Err(ApiError::Forbidden) }
    }
}

/// A signed-in user who may manage the matches of the pool the request is about.
pub struct Scorekeeper {
    pub user: User,
    pub pool: Pool,
}

impl FromRequestParts<AppState> for Scorekeeper {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, ApiError> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, app).await?;
        let InPool(pool) =
            <InPool as FromRequestParts<AppState>>::from_request_parts(parts, app).await?;
        let allowed = user.admin
            || roles::scorekeepers(&app.db.lock(), pool.tournament_id)?.contains(&user.id);
        if allowed { Ok(Self { user, pool }) } else { Err(ApiError::Forbidden) }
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
