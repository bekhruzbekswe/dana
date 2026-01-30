use crate::core::{config::Config, error::AppError};
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};

pub async fn connect(config: &Config) -> Result<SqlitePool, AppError> {
    ensure_sqlite_path(&config.database_url)?;
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;

    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&pool)
        .await?;

    Ok(pool)
}

pub async fn migrate(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::migrate!().run(pool).await?;
    Ok(())
}

fn ensure_sqlite_path(database_url: &str) -> Result<(), AppError> {
    let path = database_url
        .strip_prefix("sqlite://")
        .ok_or_else(|| AppError::Config("database_url must start with sqlite://".into()))?;

    if path.is_empty() || path == ":memory:" {
        return Ok(());
    }

    let path = if let Some(stripped) = path.strip_prefix("./") {
        stripped
    } else {
        path
    };

    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    if !std::path::Path::new(path).exists() {
        std::fs::File::create(path)?;
    }

    Ok(())
}
