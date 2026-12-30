//! A Typerek instance on an in-memory database, driven through its HTTP interface.
#![allow(dead_code, reason = "each test binary uses a different subset")]

use std::net::{Ipv4Addr, SocketAddr};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use chrono::{TimeDelta, Utc};
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;
use typerek::api;
use typerek::app::{App, AppState};
use typerek::auth::Passwords;
use typerek::config::{Config, Vapid};
use typerek::domain::{Pool, Settings, User};
use typerek::store::{Db, Timestamp, participations, pools, users};

/// The lowest cost bcrypt accepts, to keep the tests fast.
const BCRYPT_COST: u32 = 4;
pub const PASSWORD: &str = "secret123";

pub struct TestApp {
    pub state: AppState,
    router: Router,
}

pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
}

impl Response {
    /// The code of the reported error.
    pub fn error(&self) -> &str {
        self.json["error"]["code"].as_str().unwrap_or_default()
    }
}

/// A match to insert; odds are 1.5 / 3.2 / 4.0 / 1.1 / 2.1 / 1.2.
pub struct Game {
    pub starts_in: TimeDelta,
    pub score: Option<(i64, i64)>,
}

impl Game {
    pub fn upcoming() -> Self {
        Self { starts_in: TimeDelta::days(3), score: None }
    }

    pub fn started() -> Self {
        Self { starts_in: TimeDelta::hours(-1), score: None }
    }

    pub fn finished(score: (i64, i64)) -> Self {
        Self { starts_in: TimeDelta::days(-1), score: Some(score) }
    }

    pub fn starting_in(starts_in: TimeDelta) -> Self {
        Self { starts_in, score: None }
    }
}

impl TestApp {
    pub fn new() -> Self {
        Self::with_vapid(None)
    }

    pub fn with_vapid(vapid: Option<Vapid>) -> Self {
        let config = Config {
            listen_address: Ipv4Addr::LOCALHOST.into(),
            port: 0,
            trust_forwarded_for: false,
            database_path: ":memory:".into(),
            public_dir: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/public").into()),
            secret: "test-secret".into(),
            public_url: None,
            discord_url: None,
            vapid,
        };
        let passwords = Passwords::new(BCRYPT_COST).unwrap();
        let state = App::new(config, Db::open_in_memory().unwrap(), passwords).unwrap();
        let app = Self { router: api::router(state.clone()), state };
        app.pool("Euro 2028", None);
        app
    }

    /// Adds a pool, which becomes the default one. There is one from the start.
    pub fn pool(&self, tournament: &str, name: Option<&str>) -> Pool {
        pools::create(&self.state.db.lock(), tournament, name, 5).unwrap()
    }

    pub fn join(&self, pool: &Pool, user: &User) {
        participations::join(&self.state.db.lock(), pool.id, user.id).unwrap();
    }

    fn newest_pool(&self) -> Pool {
        pools::all(&self.state.db.lock()).unwrap().swap_remove(0)
    }

    /// An active participant of the newest pool whose password is [`PASSWORD`].
    pub fn user(&self, username: &str) -> User {
        let digest = bcrypt::hash(PASSWORD, BCRYPT_COST).unwrap();
        let user = {
            let conn = self.state.db.lock();
            let user = users::invite(&conn, username, None).unwrap();
            users::activate(&conn, user.id, &digest).unwrap()
        };
        self.join(&self.newest_pool(), &user);
        user
    }

    pub fn admin(&self) -> User {
        let id = self.user("admin").id;
        users::make_admin(&self.state.db.lock(), id).unwrap();
        self.reload(id)
    }

    pub fn reload(&self, id: i64) -> User {
        users::find(&self.state.db.lock(), id).unwrap().unwrap()
    }

    pub fn configure(&self, user: &User, change: impl FnOnce(&mut Settings)) {
        users::update_settings(&self.state.db.lock(), user.id, change).unwrap();
    }

    pub fn game(&self, game: &Game) -> i64 {
        let now = Utc::now();
        let tournament = self.newest_pool().tournament_id;
        let conn = self.state.db.lock();
        conn.execute(
            "INSERT INTO matches (tournament_id, team_a, team_b, start, win_a, tie, win_b, win_tie_a,
                                  win_tie_b, not_tie, result_a, result_b, created_at, updated_at)
             VALUES (?5, 'Polska', 'Niemcy', ?1, 1.5, 3.2, 4.0, 1.1, 2.1, 1.2, ?2, ?3, ?4, ?4)",
            params![
                Timestamp(now + game.starts_in),
                game.score.map(|(a, _)| a),
                game.score.map(|(_, b)| b),
                Timestamp(now),
                tournament,
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// Records a bet in the newest pool directly, regardless of when the match starts.
    pub fn answer(&self, game: i64, user: &User, bet: &str) {
        self.state
            .db
            .lock()
            .execute(
                "INSERT INTO answers (match_id, participation_id, result, created_at, updated_at)
                 SELECT ?1, id, ?3, ?4, ?4 FROM participations
                 WHERE user_id = ?2 ORDER BY pool_id DESC LIMIT 1",
                params![game, user.id, bet, Timestamp::now()],
            )
            .unwrap();
    }

    /// The first column of the first row.
    pub fn query(&self, sql: &str) -> i64 {
        self.state.db.lock().query_row(sql, [], |row| row.get(0)).unwrap()
    }

    pub fn token(&self, user: &User) -> String {
        self.state.tokens.issue_access(user, Utc::now()).unwrap()
    }

    pub async fn get(&self, path: impl AsRef<str>, user: &User) -> Response {
        self.request(Method::GET, path, Some(&self.token(user)), None).await
    }

    pub async fn send(
        &self,
        method: Method,
        path: impl AsRef<str>,
        user: &User,
        body: Value,
    ) -> Response {
        self.request(method, path, Some(&self.token(user)), Some(body)).await
    }

    pub async fn login(&self, username: &str, password: &str) -> Response {
        let body = json!({ "username": username, "password": password });
        self.request(Method::POST, "/api/v1/auth/login", None, Some(body)).await
    }

    pub async fn request(
        &self,
        method: Method,
        path: impl AsRef<str>,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Response {
        self.request_from(Ipv4Addr::LOCALHOST, &[], method, path, token, body).await
    }

    /// A request that comes from another machine, or with additional headers.
    pub async fn request_from(
        &self,
        peer: Ipv4Addr,
        headers: &[(&str, &str)],
        method: Method,
        path: impl AsRef<str>,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Response {
        let mut request = Request::builder().method(method).uri(path.as_ref());
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = match body {
            Some(json) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => request.body(Body::empty()),
        };
        let mut request = request.unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from((peer, 1234))));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.unwrap();
        Response {
            status: parts.status,
            headers: parts.headers,
            json: serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into()),
        }
    }
}
