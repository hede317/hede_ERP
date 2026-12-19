//! 内嵌 MQTT 3.1.1 轻量 Broker（替代外部 MQTT Broker / EMQX）：
//! 支持 CONNECT / SUBSCRIBE（含 `#`、`+` 通配）/ PUBLISH（QoS0 广播）/ PINGREQ / DISCONNECT。
//! 环境变量 `HEDE_ERP_MQTT_BROKER_BIND`（如 `127.0.0.1:1884`）启用。

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

pub type MqttFrame = (String, Vec<u8>);

static BUS: OnceLock<broadcast::Sender<MqttFrame>> = OnceLock::new();

fn bus() -> &'static broadcast::Sender<MqttFrame> {
    BUS.get_or_init(|| broadcast::channel(256).0)
}

fn encode_len(mut len: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
}

pub fn build_publish(topic: &str, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&(topic.len() as u16).to_be_bytes());
    body.extend_from_slice(topic.as_bytes());
    body.extend_from_slice(payload);
    let mut frame = vec![0x30];
    encode_len(body.len(), &mut frame);
    frame.extend_from_slice(&body);
    frame
}

fn topic_matches(filter: &str, topic: &str) -> bool {
    if filter == "#" || filter == topic {
        return true;
    }
    let f_parts: Vec<&str> = filter.split('/').collect();
    let t_parts: Vec<&str> = topic.split('/').collect();
    for (idx, f) in f_parts.iter().enumerate() {
        if *f == "#" {
            return true;
        }
        match t_parts.get(idx) {
            Some(t) if *f == "+" || f == t => continue,
            _ => return false,
        }
    }
    f_parts.len() == t_parts.len()
}

async fn handle_client(mut stream: TcpStream) {
    let (mut reader, mut writer) = stream.split();
    let mut rx = bus().subscribe();
    let mut subscriptions: HashSet<String> = HashSet::new();
    let mut buffer: Vec<u8> = Vec::new();
    let mut temp = [0u8; 2048];
    loop {
        tokio::select! {
            read = reader.read(&mut temp) => {
                match read {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buffer.extend_from_slice(&temp[..n]),
                }
                loop {
                    if buffer.is_empty() { break; }
                    let header = buffer[0];
                    let packet_type = header >> 4;
                    let mut multiplier = 1usize;
                    let mut remaining = 0usize;
                    let mut idx = 1usize;
                    let mut complete = false;
                    loop {
                        if idx >= buffer.len() { break; }
                        let byte = buffer[idx];
                        idx += 1;
                        remaining += ((byte & 0x7f) as usize) * multiplier;
                        if byte & 0x80 == 0 { complete = true; break; }
                        multiplier *= 128;
                        if multiplier > 128 * 128 * 128 { break; }
                    }
                    if !complete || buffer.len() < idx + remaining { break; }
                    let body = buffer[idx..idx + remaining].to_vec();
                    buffer.drain(..idx + remaining);
                    match packet_type {
                        1 => { // CONNECT
                            let _ = writer.write_all(&[0x20, 0x02, 0x00, 0x00]).await;
                        }
                        3 => { // PUBLISH (QoS0)
                            if body.len() >= 2 {
                                let topic_len = u16::from_be_bytes([body[0], body[1]]) as usize;
                                if body.len() >= 2 + topic_len {
                                    let topic = String::from_utf8_lossy(&body[2..2 + topic_len]).to_string();
                                    let payload = body[2 + topic_len..].to_vec();
                                    let _ = bus().send((topic.clone(), build_publish(&topic, &payload)));
                                }
                            }
                        }
                        8 => { // SUBSCRIBE
                            if body.len() >= 2 {
                                let pid_hi = body[0];
                                let pid_lo = body[1];
                                let mut pos = 2usize;
                                let mut granted = Vec::new();
                                while pos + 2 <= body.len() {
                                    let tlen = u16::from_be_bytes([body[pos], body[pos + 1]]) as usize;
                                    pos += 2;
                                    if pos + tlen > body.len() { break; }
                                    let filter = String::from_utf8_lossy(&body[pos..pos + tlen]).to_string();
                                    pos += tlen;
                                    if pos < body.len() { pos += 1; } // requested qos byte
                                    subscriptions.insert(filter);
                                    granted.push(0x00u8);
                                }
                                let mut reply = vec![0x90, (2 + granted.len()) as u8, pid_hi, pid_lo];
                                reply.extend_from_slice(&granted);
                                let _ = writer.write_all(&reply).await;
                            }
                        }
                        12 => { // PINGREQ
                            let _ = writer.write_all(&[0xd0, 0x00]).await;
                        }
                        14 => { // DISCONNECT
                            return;
                        }
                        _ => {}
                    }
                }
            }
            received = rx.recv() => {
                match received {
                    Ok((topic, frame)) => {
                        if subscriptions.iter().any(|filter| topic_matches(filter, &topic)) {
                            if writer.write_all(&frame).await.is_err() { break; }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        }
    }
}

pub async fn serve(listener: TcpListener) {
    loop {
        match listener.accept().await {
            Ok((stream, _addr)) => {
                tokio::spawn(handle_client(stream));
            }
            Err(err) => {
                tracing::warn!(%err, "mqtt broker accept failed");
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
}

pub async fn start_from_env() {
    if let Ok(bind) = std::env::var("HEDE_ERP_MQTT_BROKER_BIND") {
        let bind = bind.trim().to_string();
        if bind.is_empty() {
            return;
        }
        match TcpListener::bind(&bind).await {
            Ok(listener) => {
                tracing::info!("embedded mqtt broker listening on {bind}");
                serve(listener).await;
            }
            Err(err) => tracing::warn!(%err, "embedded mqtt broker bind failed: {bind}"),
        }
    }
}

#[allow(dead_code)]
fn _keep_arc(_: Arc<()>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{timeout, Duration};

    async fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
        let mut header = [0u8; 1];
        stream.read_exact(&mut header).await.unwrap();
        let mut remaining = 0usize;
        let mut mult = 1usize;
        loop {
            let mut b = [0u8; 1];
            stream.read_exact(&mut b).await.unwrap();
            remaining += ((b[0] & 0x7f) as usize) * mult;
            if b[0] & 0x80 == 0 {
                break;
            }
            mult *= 128;
        }
        let mut body = vec![0u8; remaining];
        if remaining > 0 {
            stream.read_exact(&mut body).await.unwrap();
        }
        let mut frame = vec![header[0]];
        encode_len(remaining, &mut frame);
        frame.extend_from_slice(&body);
        frame
    }

    #[tokio::test]
    async fn broker_pub_sub_ping() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener));
        let mut sub = TcpStream::connect(addr).await.unwrap();
        sub.write_all(&[0x10, 0x0c, 0x00, 0x04, b'M', b'Q', b'T', b'T', 0x04, 0x02, 0x00, 0x3c, 0x00, 0x00]).await.unwrap();
        let connack = read_frame(&mut sub).await;
        assert_eq!(connack[0], 0x20);
        // SUBSCRIBE demo/#
        sub.write_all(&[0x82, 0x0b, 0x00, 0x01, 0x00, 0x06, b'd', b'e', b'm', b'o', b'/', b'#', 0x00]).await.unwrap();
        let suback = read_frame(&mut sub).await;
        assert_eq!(suback[0], 0x90);
        let mut pubc = TcpStream::connect(addr).await.unwrap();
        pubc.write_all(&[0x10, 0x0c, 0x00, 0x04, b'M', b'Q', b'T', b'T', 0x04, 0x02, 0x00, 0x3c, 0x00, 0x00]).await.unwrap();
        let _ = read_frame(&mut pubc).await;
        pubc.write_all(&build_publish("demo/a", b"hello")).await.unwrap();
        let published = timeout(Duration::from_secs(2), read_frame(&mut sub)).await.unwrap();
        assert_eq!(published[0] >> 4, 3);
        assert!(String::from_utf8_lossy(&published).contains("hello"));
        assert!(String::from_utf8_lossy(&published).contains("demo/a"));
        sub.write_all(&[0xc0, 0x00]).await.unwrap();
        let pingresp = timeout(Duration::from_secs(2), read_frame(&mut sub)).await.unwrap();
        assert_eq!(pingresp[0], 0xd0);
    }
}
