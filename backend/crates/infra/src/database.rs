use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, migrate::Migrator};
use std::time::Duration;

/// 编译期嵌入 migrations 目录，运行时由服务端执行。
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

pub async fn new_pool(url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await?;
    Ok(pool)
}

pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    MIGRATOR.run(pool).await?;
    Ok(())
}
