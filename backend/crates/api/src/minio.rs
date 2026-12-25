//! MinIO / S3 兼容对象存储适配（轻量、零新增依赖：手写 SHA-256 / HMAC-SHA256 / SigV4，HTTP 使用 reqwest）。
//! 环境变量：
//! - HEDE_ERP_OSS_STORAGE=minio 启用对象存储（默认 local）
//! - HEDE_ERP_MINIO_ENDPOINT（如 http://127.0.0.1:9000）
//! - HEDE_ERP_MINIO_BUCKET（默认 hede-erp）
//! - HEDE_ERP_MINIO_ACCESS_KEY / HEDE_ERP_MINIO_SECRET_KEY
//! - HEDE_ERP_MINIO_REGION（默认 us-east-1）

use chrono::Utc;

#[derive(Debug, Clone)]
pub struct MinioConfig {
    pub endpoint: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    pub region: String,
}

impl MinioConfig {
    pub fn from_env() -> Option<Self> {
        if std::env::var("HEDE_ERP_OSS_STORAGE").map(|v| v.eq_ignore_ascii_case("minio")).unwrap_or(false) == false {
            return None;
        }
        let endpoint = std::env::var("HEDE_ERP_MINIO_ENDPOINT").ok()?.trim_end_matches('/').to_string();
        let access_key = std::env::var("HEDE_ERP_MINIO_ACCESS_KEY").ok()?;
        let secret_key = std::env::var("HEDE_ERP_MINIO_SECRET_KEY").ok()?;
        if endpoint.is_empty() || access_key.is_empty() || secret_key.is_empty() {
            return None;
        }
        Some(Self {
            endpoint,
            bucket: std::env::var("HEDE_ERP_MINIO_BUCKET").unwrap_or_else(|_| "hede-erp".to_string()),
            access_key,
            secret_key,
            region: std::env::var("HEDE_ERP_MINIO_REGION").unwrap_or_else(|_| "us-east-1".to_string()),
        })
    }
}

pub fn storage_mode() -> &'static str {
    if MinioConfig::from_env().is_some() {
        "minio"
    } else {
        "local"
    }
}

// ---------------------------------------------------------------------------
// SHA-256 / HMAC-SHA256 / hex（标准算法最小实现）
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, value) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for byte in block {
        inner.push(byte ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    for byte in block {
        outer.push(byte ^ 0x5c);
    }
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

fn sign(key: &[u8], msg: &str) -> [u8; 32] {
    hmac_sha256(key, msg.as_bytes())
}

/// 计算 SigV4 Authorization 头（PUT/GET/DELETE 对象，payload 为空或实际 SHA256）。
pub fn authorization_header(
    config: &MinioConfig,
    method: &str,
    key: &str,
    payload_sha256: &str,
    timestamp: &str,
) -> String {
    authorization_header_path(config, method, &format!("/{}/{}", config.bucket, key), payload_sha256, timestamp)
}

/// 对任意 canonical URI（桶级 `/bucket` 或对象级 `/bucket/key`）生成 SigV4 Authorization。
pub fn authorization_header_path(
    config: &MinioConfig,
    method: &str,
    canonical_uri: &str,
    payload_sha256: &str,
    timestamp: &str,
) -> String {
    let host = config
        .endpoint
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let date = &timestamp[..8];
    let scope = format!("{date}/{}/s3/aws4_request", config.region);
    let canonical_headers = format!(
        "host:{host}\nx-amz-content-sha256:{payload_sha256}\nx-amz-date:{timestamp}\n"
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_sha256}"
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        hex(&sha256(canonical_request.as_bytes()))
    );
    let k_date = sign(format!("AWS4{}", config.secret_key).as_bytes(), date);
    let k_region = hmac_sha256(&k_date, config.region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        config.access_key
    )
}

fn object_url(config: &MinioConfig, key: &str) -> String {
    format!("{}/{}/{}", config.endpoint, config.bucket, key)
}

fn bucket_url(config: &MinioConfig) -> String {
    format!("{}/{}", config.endpoint, config.bucket)
}

/// 桶不存在时自动创建（MinIO/S3 幂等；已存在返回 409 也视为成功）。
pub async fn ensure_bucket_with_config(config: &MinioConfig) -> Result<(), String> {
    let timestamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let payload_hash = hex(&sha256(b""));
    let canonical_uri = format!("/{}", config.bucket);
    let auth = authorization_header_path(config, "PUT", &canonical_uri, &payload_hash, &timestamp);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| err.to_string())?;
    let response = client
        .request(reqwest::Method::PUT, bucket_url(config))
        .header("x-amz-date", &timestamp)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Authorization", auth)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    let status = response.status();
    if status.is_success() || status.as_u16() == 409 {
        Ok(())
    } else {
        Err(format!("minio create bucket {} {}", status, response.text().await.unwrap_or_default()))
    }
}

async fn request(
    config: &MinioConfig,
    method: reqwest::Method,
    key: &str,
    body: Vec<u8>,
) -> Result<reqwest::Response, String> {
    let timestamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let payload_hash = hex(&sha256(&body));
    let auth = authorization_header(config, method.as_str(), key, &payload_hash, &timestamp);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| err.to_string())?;
    let request = client
        .request(method.clone(), object_url(config, key))
        .header("x-amz-date", &timestamp)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Authorization", auth);
    let request = if method == reqwest::Method::PUT {
        request.body(body)
    } else {
        request
    };
    request.send().await.map_err(|err| err.to_string())
}

pub async fn put_with_config(config: &MinioConfig, key: &str, bytes: &[u8]) -> Result<(), String> {
    ensure_bucket_with_config(config).await?;
    let response = request(config, reqwest::Method::PUT, key, bytes.to_vec()).await?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("minio PUT {} {}", response.status(), response.text().await.unwrap_or_default()))
    }
}

pub async fn get_with_config(config: &MinioConfig, key: &str) -> Result<Vec<u8>, String> {
    let response = request(config, reqwest::Method::GET, key, Vec::new()).await?;
    if response.status().is_success() {
        response.bytes().await.map(|b| b.to_vec()).map_err(|err| err.to_string())
    } else {
        Err(format!("minio GET {}", response.status()))
    }
}

pub async fn delete_with_config(config: &MinioConfig, key: &str) -> Result<(), String> {
    let response = request(config, reqwest::Method::DELETE, key, Vec::new()).await?;
    if response.status().is_success() || response.status().as_u16() == 404 {
        Ok(())
    } else {
        Err(format!("minio DELETE {}", response.status()))
    }
}

pub async fn put_object(key: &str, bytes: &[u8]) -> Result<(), String> {
    let config = MinioConfig::from_env().ok_or_else(|| "minio not configured".to_string())?;
    put_with_config(&config, key, bytes).await
}

pub async fn get_object(key: &str) -> Result<Vec<u8>, String> {
    let config = MinioConfig::from_env().ok_or_else(|| "minio not configured".to_string())?;
    get_with_config(&config, key).await
}

pub async fn delete_object(key: &str) -> Result<(), String> {
    let config = MinioConfig::from_env().ok_or_else(|| "minio not configured".to_string())?;
    delete_with_config(&config, key).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn hmac_known_vector() {
        // RFC 4231 Test Case 2
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn sigv4_authorization_shape() {
        let config = MinioConfig {
            endpoint: "http://127.0.0.1:9000".to_string(),
            bucket: "hede-erp".to_string(),
            access_key: "minioadmin".to_string(),
            secret_key: "minioadmin".to_string(),
            region: "us-east-1".to_string(),
        };
        let header = authorization_header(&config, "GET", "demo.txt", &hex(&sha256(b"")), "20261220T080000Z");
        assert!(header.starts_with("AWS4-HMAC-SHA256 Credential=minioadmin/20261220/us-east-1/s3/aws4_request"));
        assert!(header.contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date"));
        assert!(header.contains("Signature="));
    }

    #[tokio::test]
    async fn minio_roundtrip_with_mock_s3() {
        use std::collections::HashMap;
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        use tokio::sync::Mutex;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let store: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        let auths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let store_srv = store.clone();
        let auths_srv = auths.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let store = store_srv.clone();
                let auths = auths_srv.clone();
                tokio::spawn(async move {
                    let mut buf: Vec<u8> = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end;
                    let mut content_len;
                    loop {
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = pos + 4;
                            let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                            content_len = head
                                .lines()
                                .find_map(|line| {
                                    let (k, v) = line.split_once(':')?;
                                    if k.eq_ignore_ascii_case("content-length") {
                                        v.trim().parse::<usize>().ok()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                            if buf.len() >= header_end + content_len {
                                break;
                            }
                        }
                    }
                    let head = String::from_utf8_lossy(&buf[..header_end - 4]).to_string();
                    let mut lines = head.lines();
                    let request_line = lines.next().unwrap_or("");
                    let mut parts = request_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("").to_string();
                    for line in lines {
                        if let Some((key, value)) = line.split_once(':') {
                            if key.eq_ignore_ascii_case("authorization") {
                                auths.lock().await.push(value.trim().to_string());
                            }
                        }
                    }
                    let body = buf[header_end..header_end + content_len].to_vec();
                    let (status, payload) = match method {
                        "PUT" => {
                            store.lock().await.insert(path.clone(), body);
                            ("200 OK", Vec::new())
                        }
                        "GET" => match store.lock().await.get(&path).cloned() {
                            Some(data) => ("200 OK", data),
                            None => ("404 Not Found", Vec::new()),
                        },
                        "DELETE" => {
                            store.lock().await.remove(&path);
                            ("204 No Content", Vec::new())
                        }
                        _ => ("405 Method Not Allowed", Vec::new()),
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = sock.write_all(response.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        });
        let config = MinioConfig {
            endpoint: format!("http://{addr}"),
            bucket: "hede-erp".to_string(),
            access_key: "minioadmin".to_string(),
            secret_key: "minioadmin".to_string(),
            region: "us-east-1".to_string(),
        };
        put_with_config(&config, "demo.txt", b"hello minio").await.unwrap();
        let got = get_with_config(&config, "demo.txt").await.unwrap();
        assert_eq!(got, b"hello minio");
        delete_with_config(&config, "demo.txt").await.unwrap();
        assert!(get_with_config(&config, "demo.txt").await.is_err());
        let seen = auths.lock().await.clone();
        // put_with_config 上传前先 PUT 桶自动建桶（幂等，已存在返回 200/409），故共 5 次签名请求
        assert_eq!(seen.len(), 5);
        assert!(seen.iter().all(|a| a.starts_with("AWS4-HMAC-SHA256 Credential=minioadmin/")));
        server.abort();
    }

}
