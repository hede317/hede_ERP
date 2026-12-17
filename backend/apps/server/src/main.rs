mod workers;

use std::net::SocketAddr;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://nexus:nexus_dev@127.0.0.1:5432/nexus_rust_skeleton".to_string()
    });
    let pool = hede_infra::new_pool(&database_url).await?;
    hede_infra::migrate(&pool).await?;
    tracing::info!("database ready");

    workers::spawn_webhook_worker(pool.clone());
    workers::spawn_mqtt_worker(pool.clone());

    let bind_addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".to_string())
        .parse()?;

    let app = hede_api::build_router(hede_api::AppState {
        pool,
        captcha: Default::default(),
    });
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    tracing::info!(%bind_addr, "hede-ERP listening");

    axum::serve(listener, app).await?;
    Ok(())
}
