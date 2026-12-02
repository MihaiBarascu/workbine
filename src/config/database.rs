use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};
use url::Url;

fn build_postgres_url(env: &Env) -> String {
    let host = env
        .get::<String>("DB_HOST")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "127.0.0.1".into());
    let port = env.get::<u16>("DB_PORT").unwrap_or(5432);
    let database = env
        .get::<String>("DB_DATABASE")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "laravel".into());
    let username = env
        .get::<String>("DB_USERNAME")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "postgres".into());
    let password = env.get::<String>("DB_PASSWORD").filter(|s| !s.is_empty());

    let mut url = Url::parse("postgres://127.0.0.1").expect("valid base postgres url");
    let _ = url.set_host(Some(&host));
    let _ = url.set_port(Some(port));
    let _ = url.set_username(&username);
    if let Some(password) = password {
        let _ = url.set_password(Some(&password));
    }
    url.set_path(&format!("/{database}"));
    url.to_string()
}

fn build_sqlite_url(env: &Env) -> String {
    match env.get::<String>("DB_DATABASE").filter(|s| !s.is_empty()) {
        Some(db) if db != ":memory:" => format!("sqlite://{db}?mode=rwc"),
        _ => "sqlite::memory:".into(),
    }
}

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    let pg_url = build_postgres_url(env);
    let sqlite_url = build_sqlite_url(env);

    database
        .add_connection("postgres", ConnectionConfig::new(pg_url.clone()))
        .add_connection("pgsql", ConnectionConfig::new(pg_url))
        .add_connection("sqlite", ConnectionConfig::new(sqlite_url))
        .apply_env(env);

    database
}
