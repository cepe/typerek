use std::env;
use std::path::Path;

use anyhow::{Context, Result, bail};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;
use tracing_subscriber::EnvFilter;
use typerek::app::{App, AppState};
use typerek::auth::Passwords;
use typerek::config::{self, Config};
use typerek::domain::{NewPassword, Username};
use typerek::services::accounts;
use typerek::store::Db;
use typerek::{api, import, push};

const USAGE: &str = "\
Usage: typerek [COMMAND]

Commands:
  serve              Run the web server (default)
  import <MANIFEST>  Import past editions into an empty database
  backup <FILE>      Write a consistent copy of the database, also while serving
  create-admin       Create the account given by TYPEREK_ADMIN_USERNAME and
                     TYPEREK_ADMIN_PASSWORD
  vapid-keys         Generate a key pair for push notifications";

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
        ["backup", file] => backup(file),
        ["create-admin"] => create_admin().await,
        ["vapid-keys"] => {
            print_vapid_keys();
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
    let listener = TcpListener::bind(("0.0.0.0", app.config.port)).await?;
    tracing::info!("listening on {}", listener.local_addr()?);

    tokio::spawn(push::run_schedule(app.clone()));
    let (stop, stopped) = oneshot::channel();
    let mut worker = tokio::spawn(push::run_worker(app.clone(), stopped));
    let server = axum::serve(listener, api::router(app)).with_graceful_shutdown(shutdown());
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
    let mut terminate = signal(SignalKind::terminate()).expect("cannot listen for SIGTERM");
    tokio::select! {
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("shutting down");
}

fn import(manifest: &Path) -> Result<()> {
    let db = Db::open(&config::database_path()?)?;
    for edition in import::run(&mut db.lock(), manifest)? {
        println!("{edition}");
    }
    Ok(())
}

fn backup(file: &str) -> Result<()> {
    let db = Db::open_existing(&config::database_path()?)?;
    db.backup(file)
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

fn print_vapid_keys() {
    let (public, private) = push::generate_keys();
    println!("VAPID_PUBLIC_KEY={public}\nVAPID_PRIVATE_KEY={private}");
}
