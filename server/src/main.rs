use std::env;
use std::net::SocketAddr;
use std::path::Path;

use anyhow::{Context, Result, bail};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tracing_subscriber::EnvFilter;
use typerek::app::{App, AppState};
use typerek::auth::Passwords;
use typerek::config::{self, Config};
use typerek::domain::{NewPassword, Username};
use typerek::services::accounts;
use typerek::store::{self, Db};
use typerek::{api, import, push};

const USAGE: &str = "\
Usage: typerek [COMMAND]

Commands:
  serve              Run the web server (default)
  import <MANIFEST>  Import past editions into an empty database
  backup <FILE>      Write a consistent copy of the database, also while serving
  create-admin       Create the account given by TYPEREK_ADMIN_USERNAME and
                     TYPEREK_ADMIN_PASSWORD
  vapid-key          Generate a key for push notifications";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["serve"] => serve(app()?).await,
        ["import", manifest] => import(Path::new(manifest)),
        ["backup", file] => store::backup(&config::database_path()?, file),
        ["create-admin"] => create_admin().await,
        ["vapid-key"] => {
            println!("VAPID_PRIVATE_KEY={}", push::generate_key());
            Ok(())
        }
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("unknown command\n\n{USAGE}"),
    }
}

fn app() -> Result<AppState> {
    let config = Config::from_env()?;
    let db = Db::open(&config.database_path)?;
    App::new(config, db, passwords()?)
}

fn passwords() -> Result<Passwords> {
    Passwords::new(Passwords::DEFAULT_COST)
}

async fn serve(app: AppState) -> Result<()> {
    let listener = TcpListener::bind((app.config.listen_address, app.config.port)).await?;
    tracing::info!("listening on {}", listener.local_addr()?);

    tokio::spawn(push::run_schedule(app.clone()));
    let (stop, stopped) = oneshot::channel();
    let mut worker = tokio::spawn(push::run_worker(app.clone(), stopped));
    let router = api::router(app).into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, router).with_graceful_shutdown(shutdown());
    tokio::select! {
        result = server => result?,
        // The worker only ever stops by itself because it cannot be configured.
        result = &mut worker => return result?.context("push worker failed"),
    }
    // Lets the worker record what it has already sent.
    drop(stop);
    worker.await?
}

async fn shutdown() {
    tokio::select! {
        () = terminated() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("shutting down");
}

#[cfg(unix)]
async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};

    signal(SignalKind::terminate()).expect("cannot listen for SIGTERM").recv().await;
}

/// Windows has no SIGTERM; Ctrl+C stops the server there.
#[cfg(not(unix))]
async fn terminated() {
    std::future::pending::<()>().await;
}

fn import(manifest: &Path) -> Result<()> {
    let db = Db::open(&config::database_path()?)?;
    for edition in import::run(&mut db.lock(), manifest)? {
        println!("{edition}");
    }
    Ok(())
}

async fn create_admin() -> Result<()> {
    let username =
        config::optional("TYPEREK_ADMIN_USERNAME").context("TYPEREK_ADMIN_USERNAME must be set")?;
    let password =
        config::optional("TYPEREK_ADMIN_PASSWORD").context("TYPEREK_ADMIN_PASSWORD must be set")?;
    let username = Username::new(&username)?;
    let digest = passwords()?.hash(NewPassword::new(password)?).await?;
    let db = Db::open(&config::database_path()?)?;

    accounts::create_admin(&mut db.lock(), &username, &digest).context("cannot create the user")?;
    println!("Created admin {}", username.as_str());
    Ok(())
}
