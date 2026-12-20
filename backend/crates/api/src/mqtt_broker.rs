//! 内嵌 MQTT 3.1.1 轻量 Broker（替代外部 MQTT Broker / EMQX）：
//! 支持 CONNECT（解析 clean session / 遗嘱消息 will）/ SUBSCRIBE（含 `#`、`+` 通配）/
//! PUBLISH（QoS0 广播、QoS1 PUBACK、QoS2 PUBREC/PUBREL/PUBCOMP）/ PUBREL / PINGREQ / DISCONNECT；
//! 非正常断开时发布遗嘱消息。环境变量 `HEDE_ERP_MQTT_BROKER_BIND`（如 `127.0.0.1:1884`）启用。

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
    let mut will: Option<(String, Vec<u8>)> = None;
    let mut clean_disconnect = false;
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
                            // 解析可变头：协议名(2+len) 协议级别(1) 连接标志(1) keepalive(2)
                            if body.len() >= 10 {
                                let mut pos = 2usize;
                                let plen = u16::from_be_bytes([body[0], body[1]]) as usize;
                                pos += plen;
                                if pos + 4 <= body.len() {
                                    let flags = body[pos + 1];
                                    pos += 4;
                                    let cid_len = u16::from_be_bytes([body[pos], body[pos + 1]]) as usize;
                                    pos += 2 + cid_len;
                                    // 遗嘱标志：bit2；遗嘱 QoS：bit3-4；遗嘱主题与载荷
                                    if flags & 0x04 != 0 && pos + 2 <= body.len() {
                                        let tlen = u16::from_be_bytes([body[pos], body[pos + 1]]) as usize;
                                        pos += 2;
                                        if pos + tlen <= body.len() {
                                            let will_topic = String::from_utf8_lossy(&body[pos..pos + tlen]).to_string();
                                            pos += tlen;
                                            if pos + 2 <= body.len() {
                                                let mlen = u16::from_be_bytes([body[pos], body[pos + 1]]) as usize;
                                                pos += 2;
                                                let end = (pos + mlen).min(body.len());
                                                let will_payload = body[pos..end].to_vec();
                                                if !will_topic.is_empty() {
                                                    will = Some((will_topic, will_payload));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            let _ = writer.write_all(&[0x20, 0x02, 0x00, 0x00]).await;
                        }
                        3 => { // PUBLISH（QoS0 广播 / QoS1 PUBACK / QoS2 PUBREC）
                            if body.len() >= 2 {
                                let topic_len = u16::from_be_bytes([body[0], body[1]]) as usize;
                                if body.len() >= 2 + topic_len {
                                    let topic = String::from_utf8_lossy(&body[2..2 + topic_len]).to_string();
                                    let qos = (header >> 1) & 0x03;
                                    let mut payload_start = 2 + topic_len;
                                    let mut packet_id: Option<[u8; 2]> = None;
                                    if qos > 0 && body.len() >= payload_start + 2 {
                                        packet_id = Some([body[payload_start], body[payload_start + 1]]);
                                        payload_start += 2;
                                    }
                                    let payload = if payload_start <= body.len() {
                                        body[payload_start..].to_vec()
                                    } else {
                                        Vec::new()
                                    };
                                    if qos == 1 {
                                        if let Some(pid) = packet_id {
                                            let _ = writer.write_all(&[0x40, 0x02, pid[0], pid[1]]).await;
                                        }
                                    } else if qos == 2 {
                                        if let Some(pid) = packet_id {
                                            let _ = writer.write_all(&[0x50, 0x02, pid[0], pid[1]]).await;
                                        }
                                    }
                                    let _ = bus().send((topic.clone(), build_publish(&topic, &payload)));
                                }
                            }
                        }
                        6 => { // PUBREL（QoS2 第二步）→ PUBCOMP
                            if body.len() >= 2 {
                                let _ = writer.write_all(&[0x70, 0x02, body[0], body[1]]).await;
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
                            clean_disconnect = true;
                            break;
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
    // 非正常断开（未发送 DISCONNECT）时发布遗嘱消息
    if !clean_disconnect {
        if let Some((topic, payload)) = will {
            let _ = bus().send((topic.clone(), build_publish(&topic, &payload)));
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

    fn connect_frame(client_id: &str, flags: u8, will: Option<(&str, &[u8])>) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&[0x00, 0x04, b'M', b'Q', b'T', b'T', 0x04, flags, 0x00, 0x3c]);
        body.extend_from_slice(&(client_id.len() as u16).to_be_bytes());
        body.extend_from_slice(client_id.as_bytes());
        if let Some((topic, payload)) = will {
            body.extend_from_slice(&(topic.len() as u16).to_be_bytes());
            body.extend_from_slice(topic.as_bytes());
            body.extend_from_slice(&(payload.len() as u16).to_be_bytes());
            body.extend_from_slice(payload);
        }
        let mut frame = vec![0x10];
        encode_len(body.len(), &mut frame);
        frame.extend_from_slice(&body);
        frame
    }

    #[tokio::test]
    async fn broker_qos1_qos2_and_will() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener));
        let mut sub = TcpStream::connect(addr).await.unwrap();
        sub.write_all(&connect_frame("sub1", 0x02, None)).await.unwrap();
        let _ = read_frame(&mut sub).await;
        let mut sub_body = vec![0x00, 0x01];
        for filter in ["qos/#", "will/#"] {
            sub_body.extend_from_slice(&(filter.len() as u16).to_be_bytes());
            sub_body.extend_from_slice(filter.as_bytes());
            sub_body.push(0x00);
        }
        let mut sub_frame = vec![0x82];
        encode_len(sub_body.len(), &mut sub_frame);
        sub_frame.extend_from_slice(&sub_body);
        sub.write_all(&sub_frame).await.unwrap();
        let suback = read_frame(&mut sub).await;
        assert_eq!(suback[0], 0x90);

        let mut pubc = TcpStream::connect(addr).await.unwrap();
        pubc.write_all(&connect_frame("pub1", 0x06, Some(("will/offline", b"bye"))))
            .await
            .unwrap();
        let _ = read_frame(&mut pubc).await;

        // QoS1：PUBLISH -> PUBACK，订阅者收到消息
        let mut p1 = Vec::new();
        p1.extend_from_slice(&(5u16).to_be_bytes());
        p1.extend_from_slice(b"qos/a");
        p1.extend_from_slice(&[0x00, 0x01]);
        p1.extend_from_slice(b"hello1");
        let mut f1 = vec![0x32];
        encode_len(p1.len(), &mut f1);
        f1.extend_from_slice(&p1);
        pubc.write_all(&f1).await.unwrap();
        let puback = timeout(Duration::from_secs(2), read_frame(&mut pubc)).await.unwrap();
        assert_eq!(puback, vec![0x40, 0x02, 0x00, 0x01]);
        let got1 = timeout(Duration::from_secs(2), read_frame(&mut sub)).await.unwrap();
        let got1_text = String::from_utf8_lossy(&got1);
        assert!(got1_text.contains("qos/a") && got1_text.contains("hello1"));

        // QoS2：PUBLISH -> PUBREC，PUBREL -> PUBCOMP，订阅者收到消息
        let mut p2 = Vec::new();
        p2.extend_from_slice(&(5u16).to_be_bytes());
        p2.extend_from_slice(b"qos/b");
        p2.extend_from_slice(&[0x00, 0x02]);
        p2.extend_from_slice(b"hello2");
        let mut f2 = vec![0x34];
        encode_len(p2.len(), &mut f2);
        f2.extend_from_slice(&p2);
        pubc.write_all(&f2).await.unwrap();
        let pubrec = timeout(Duration::from_secs(2), read_frame(&mut pubc)).await.unwrap();
        assert_eq!(pubrec, vec![0x50, 0x02, 0x00, 0x02]);
        let got2 = timeout(Duration::from_secs(2), read_frame(&mut sub)).await.unwrap();
        let got2_text = String::from_utf8_lossy(&got2);
        assert!(got2_text.contains("qos/b") && got2_text.contains("hello2"));
        pubc.write_all(&[0x62, 0x02, 0x00, 0x02]).await.unwrap();
        let pubcomp = timeout(Duration::from_secs(2), read_frame(&mut pubc)).await.unwrap();
        assert_eq!(pubcomp, vec![0x70, 0x02, 0x00, 0x02]);

        // 异常断开（未发 DISCONNECT）→ 发布遗嘱消息
        drop(pubc);
        let mut will_seen = false;
        for _ in 0..5 {
            match timeout(Duration::from_secs(2), read_frame(&mut sub)).await {
                Ok(frame) => {
                    let text = String::from_utf8_lossy(&frame);
                    if text.contains("will/offline") && text.contains("bye") {
                        will_seen = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        assert!(will_seen, "will message should be published on abnormal disconnect");
    }
}
