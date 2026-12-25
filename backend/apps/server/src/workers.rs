use std::time::Duration;

use hede_ERP_infra::repositories::integration;
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::PgPool;

pub fn spawn_webhook_worker(pool: PgPool) {
    tokio::spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        loop {
            match integration::pending_deliveries(&pool, 20).await {
                Ok(items) => {
                    for item in items {
                        let result = client
                            .post(&item.target_url)
                            .header("X-Hede-ERP-Event", &item.event_type)
                            .json(&item.payload)
                            .send()
                            .await;
                        match result {
                            Ok(resp) if resp.status().is_success() => {
                                let _ = integration::mark_delivery(&pool, item.id, true, None).await;
                            }
                            Ok(resp) => {
                                let err = format!("HTTP {}", resp.status());
                                let _ =
                                    integration::mark_delivery(&pool, item.id, false, Some(&err))
                                        .await;
                            }
                            Err(err) => {
                                let _ = integration::mark_delivery(
                                    &pool,
                                    item.id,
                                    false,
                                    Some(&err.to_string()),
                                )
                                .await;
                            }
                        }
                    }
                }
                Err(err) => tracing::warn!(%err, "webhook worker query failed"),
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}

fn parse_broker(raw: &str) -> (String, u16) {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("tcp://")
        .or_else(|| trimmed.strip_prefix("mqtt://"))
        .unwrap_or(trimmed);
    match rest.rsplit_once(':') {
        Some((host, port)) => (
            host.trim_matches('/').to_string(),
            port.parse().unwrap_or(1883),
        ),
        None => (rest.trim_matches('/').to_string(), 1883),
    }
}

pub fn spawn_mqtt_worker(pool: PgPool) {
    let enabled = std::env::var("MQTT_ENABLED")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    if !enabled {
        tracing::info!("MQTT worker disabled (set MQTT_ENABLED=true to enable)");
        return;
    }

    let broker = std::env::var("MQTT_BROKER_URL")
        .unwrap_or_else(|_| "tcp://127.0.0.1:18883".to_string());
    let topic = std::env::var("MQTT_TOPIC").unwrap_or_else(|_| "hede_ERP/iot/#".to_string());
    let client_id = std::env::var("MQTT_CLIENT_ID").unwrap_or_else(|_| "hede_ERP-bridge".to_string());
    let username = std::env::var("MQTT_USERNAME").ok().filter(|v| !v.trim().is_empty());
    let password = std::env::var("MQTT_PASSWORD").ok().filter(|v| !v.is_empty());
    let clean_session = std::env::var("MQTT_CLEAN_SESSION")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    let (host, port) = parse_broker(&broker);

    tokio::spawn(async move {
        loop {
            let mut options = rumqttc::MqttOptions::new(client_id.clone(), host.clone(), port);
            options.set_keep_alive(Duration::from_secs(30));
            // 默认 clean_session=false：由 Broker 保存订阅与离线 QoS1 消息，后端重启后自动补收。
            options.set_clean_session(clean_session);
            if let Some(user) = &username {
                options.set_credentials(user.clone(), password.clone().unwrap_or_default());
            }
            let (client, mut eventloop) = rumqttc::AsyncClient::new(options, 64);

            loop {
                match eventloop.poll().await {
                    Ok(rumqttc::Event::Incoming(rumqttc::Packet::ConnAck(_))) => {
                        tracing::info!(%broker, %topic, "MQTT connected");
                        if let Err(err) = client
                            .subscribe(topic.clone(), rumqttc::QoS::AtLeastOnce)
                            .await
                        {
                            tracing::warn!(%err, "MQTT subscribe failed");
                        }
                    }
                    Ok(rumqttc::Event::Incoming(rumqttc::Packet::Publish(publish))) => {
                        let raw = String::from_utf8_lossy(&publish.payload).to_string();
                        let json: Value = serde_json::from_str(&raw)
                            .unwrap_or_else(|_| serde_json::json!({ "raw": raw }));
                        let device_code = publish
                            .topic
                            .split('/')
                            .nth(2)
                            .filter(|value| !value.is_empty())
                            .unwrap_or("mqtt-device")
                            .to_string();
                        let metric = json
                            .get("metric")
                            .and_then(Value::as_str)
                            .unwrap_or("value")
                            .to_string();
                        let value: Option<Decimal> = json
                            .get("value")
                            .and_then(|value| serde_json::from_value::<Decimal>(value.clone()).ok());
                        let input = integration::IotIngest {
                            device_code: device_code.clone(),
                            metric: Some(metric),
                            value,
                            payload: Some(json.clone()),
                            tenant_id: None,
                            source: Some("MQTT".to_string()),
                        };
                        match integration::insert_telemetry(&pool, input, "MQTT", hede_ERP_api::locale::resolve(&Default::default(), None)).await {
                            Ok(row) => tracing::info!(id = row.id, device = %row.device_code, "MQTT telemetry stored"),
                            Err(err) => tracing::warn!(%err, "MQTT telemetry insert failed"),
                        }
                        // 同时桥接到 hede_ERP IoT 核心遥测表（仅当设备已登记在 iot_device）。
                        match hede_ERP_api::iot_core::ingest_mqtt_payload(&pool, &device_code, &json).await {
                            Ok(Some(_)) => tracing::info!(device = %device_code, "MQTT telemetry bridged into IoT core"),
                            Ok(None) => {}
                            Err(err) => tracing::warn!(%err, "MQTT IoT core bridge failed"),
                        }
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::warn!(%err, "MQTT connection error, retrying in 5s");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// BPMN 定时边界事件后台调度：定期扫描到期 PENDING 任务并推进超时分支。
/// 可通过 `HEDE_ERP_BPMN_TIMER_INTERVAL_MS` 调整轮询间隔（默认 5000ms）。
pub fn spawn_bpmn_timer_worker(pool: PgPool) {
    let interval_ms = std::env::var("HEDE_ERP_BPMN_TIMER_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5000)
        .clamp(500, 600_000);
    tokio::spawn(async move {
        loop {
            match hede_ERP_api::erp::bpmn::run_due_timers(&pool, None).await {
                Ok(result) => {
                    let checked = result.get("checked").and_then(Value::as_u64).unwrap_or(0);
                    let escalated = result
                        .get("escalated")
                        .and_then(Value::as_array)
                        .map(|items| items.len())
                        .unwrap_or(0);
                    if checked > 0 || escalated > 0 {
                        tracing::info!(checked, escalated, "bpmn timer worker scanned due tasks");
                    }
                }
                Err(_err) => tracing::warn!("bpmn timer worker failed"),
            }
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        }
    });
}

/// 事件队列消费 worker：轮询 ext_event_message，跨租户原子领取到期 PENDING 消息并轻量消费。
/// 可通过 `HEDE_ERP_EVENT_WORKER_INTERVAL_MS` 调整轮询间隔（默认 5000ms）。
pub fn spawn_event_queue_worker(pool: PgPool) {
    let interval_ms = std::env::var("HEDE_ERP_EVENT_WORKER_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5000)
        .clamp(200, 600_000);
    tokio::spawn(async move {
        loop {
            match hede_ERP_api::erp::more_ext::process_event_queue_once(&pool, 50).await {
                Ok(0) => {}
                Ok(count) => tracing::info!(count, "event queue worker processed messages"),
                Err(err) => tracing::warn!(%err, "event queue worker poll failed"),
            }
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        }
    });
}

/// 业务发件箱消费 worker：轮询 wm_trace_outbox，处理委外逐件发号等异步事件。
/// 可通过 `HEDE_ERP_OUTBOX_INTERVAL_MS` 调整轮询间隔（默认 2000ms）。
pub fn spawn_outbox_worker(pool: PgPool) {
    let interval_ms = std::env::var("HEDE_ERP_OUTBOX_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(2000)
        .clamp(200, 60_000);
    tokio::spawn(async move {
        loop {
            match hede_ERP_api::erp::outbox::process_outbox_once(&pool, 20).await {
                Ok(0) => {}
                Ok(count) => tracing::info!(count, "outbox worker processed events"),
                Err(err) => tracing::warn!(%err, "outbox worker poll failed"),
            }
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        }
    });
}


/// 预留超时自动释放 worker：轮询到期 ACTIVE 预留并释放库存占用。
/// 可通过 `HEDE_ERP_RESERVATION_EXPIRY_INTERVAL_MS` 调整轮询间隔（默认 5000ms）。
pub fn spawn_reservation_expiry_worker(pool: PgPool) {
    let interval_ms = std::env::var("HEDE_ERP_RESERVATION_EXPIRY_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5000)
        .clamp(500, 600_000);
    tokio::spawn(async move {
        loop {
            match hede_ERP_api::erp::warehouse_day8::expire_due_reservations(&pool, 100).await {
                Ok(result) => {
                    let count = result.get("expiredCount").and_then(Value::as_u64).unwrap_or(0);
                    if count > 0 {
                        tracing::info!(count, "reservation expiry worker released timed-out reservations");
                    }
                }
                Err(_) => tracing::warn!("reservation expiry worker failed"),
            }
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        }
    });
}
