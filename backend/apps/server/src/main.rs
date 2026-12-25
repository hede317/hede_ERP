// 品牌标识统一为 hede_ERP，crate 名保留大写 ERP 以与产品名一致。
#![allow(non_snake_case)]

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

    if let Err(issues) = hede_ERP_api::security::validate_production_config() {
        for issue in &issues {
            tracing::error!(target: "security", "{issue}");
            eprintln!("[security] {issue}");
        }
        anyhow::bail!("production security configuration invalid: {}", issues.join("; "));
    }
    if hede_ERP_api::security::is_production() {
        tracing::info!(target: "security", "production security configuration validated");
    }

    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP".to_string()
    });
    let pool = hede_ERP_infra::new_pool(&database_url).await?;
    hede_ERP_infra::migrate(&pool).await?;
    tracing::info!("database ready");

    workers::spawn_webhook_worker(pool.clone());
    workers::spawn_mqtt_worker(pool.clone());
    workers::spawn_outbox_worker(pool.clone());
    workers::spawn_bpmn_timer_worker(pool.clone());
    workers::spawn_event_queue_worker(pool.clone());
    workers::spawn_reservation_expiry_worker(pool.clone());

    let bind_addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8082".to_string())
        .parse()?;

    tokio::spawn(hede_ERP_api::mqtt_broker::start_from_env());
    let app = hede_ERP_api::build_router(hede_ERP_api::AppState {
        pool,
        cache: hede_ERP_api::cache::CacheStore::from_env(),
    });
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    tracing::info!(%bind_addr, "hede_ERP listening");

    axum::serve(listener, app).await?;
    Ok(())
}
