//! 原 Vue 登录页兼容的认证接口（RuoYi 风格响应）。
//! 验证码存内存（单实例 POC）；生产应换 Redis。JWT 密钥读 HEDE_JWT_SECRET。

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use image::codecs::gif::GifEncoder;
use image::{Frame, Rgba, RgbaImage};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::routes::AppState;

#[derive(Clone)]
pub struct CaptchaEntry {
    pub code: String,
    pub expires_at: Instant,
}

pub type CaptchaStore = Arc<Mutex<HashMap<String, CaptchaEntry>>>;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tenant/list", get(tenant_list))
        .route("/code", get(captcha_code))
        .route("/login", post(login))
        .route("/logout", post(logout))
}

fn ok(data: Value) -> Json<Value> {
    Json(json!({"code": 200, "msg": "操作成功", "data": data}))
}

fn fail(msg: &str) -> Json<Value> {
    Json(json!({"code": 500, "msg": msg}))
}

async fn tenant_list(State(state): State<AppState>) -> Json<Value> {
    let mut list = Vec::new();
    if let Ok(rows) = sqlx::query(
        "SELECT tenant_id, company_name, domain FROM sys_tenant \
         WHERE status = '0' AND del_flag = '0' ORDER BY id LIMIT 100",
    )
    .fetch_all(&state.pool)
    .await
    {
        for row in rows {
            let tenant_id: String = row.try_get("tenant_id").unwrap_or_default();
            let company_name: String = row.try_get("company_name").unwrap_or_default();
            let domain: Option<String> = row.try_get("domain").ok().flatten();
            list.push(json!({
                "tenantId": tenant_id,
                "companyName": company_name,
                "domain": domain,
            }));
        }
    }
    if list.is_empty() {
        list.push(json!({
            "tenantId": "000000",
            "companyName": "hede-ERP 演示租户",
            "domain": null,
        }));
    }
    ok(json!({"tenantEnabled": true, "voList": list}))
}

async fn captcha_code(State(state): State<AppState>) -> Json<Value> {
    let bytes = Uuid::new_v4().into_bytes();
    let mut code = String::with_capacity(4);
    for index in 0..4 {
        code.push(char::from(b'0' + (bytes[index] % 10)));
    }

    let gif = match render_captcha_gif(&code) {
        Ok(gif) => gif,
        Err(err) => return fail(&format!("验证码生成失败: {err}")),
    };
    let img = base64::engine::general_purpose::STANDARD.encode(gif);
    let uuid = Uuid::new_v4().simple().to_string();
    if let Ok(mut store) = state.captcha.lock() {
        let now = Instant::now();
        store.retain(|_, entry| entry.expires_at > now);
        store.insert(
            uuid.clone(),
            CaptchaEntry {
                code: code.clone(),
                expires_at: now + Duration::from_secs(300),
            },
        );
    }
    let mut data = json!({"captchaEnabled": true, "uuid": uuid, "img": img});
    if std::env::var("HEDE_CAPTCHA_DEBUG").map(|v| v == "true").unwrap_or(false) {
        data["debugCode"] = json!(code);
    }
    ok(data)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginRequest {
    tenant_id: Option<String>,
    username: Option<String>,
    password: Option<String>,
    code: Option<String>,
    uuid: Option<String>,
    client_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    tenant_id: String,
    username: String,
    iat: usize,
    exp: usize,
}

fn jwt_secret() -> String {
    std::env::var("HEDE_JWT_SECRET")
        .unwrap_or_else(|_| "hede-erp-dev-secret-change-me".to_string())
}

async fn login(State(state): State<AppState>, Json(body): Json<LoginRequest>) -> Json<Value> {
    let tenant_id = body.tenant_id.unwrap_or_default().trim().to_string();
    let username = body.username.unwrap_or_default().trim().to_string();
    let password = body.password.unwrap_or_default();
    let code = body.code.unwrap_or_default().trim().to_string();
    let uuid = body.uuid.unwrap_or_default().trim().to_string();
    let client_id = body
        .client_id
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "hede-erp-poc".to_string());

    if tenant_id.is_empty() {
        return fail("租户编号不能为空");
    }
    if username.is_empty() {
        return fail("用户名不能为空");
    }
    if password.is_empty() {
        return fail("密码不能为空");
    }
    if code.is_empty() || uuid.is_empty() {
        return fail("验证码不能为空");
    }

    let captcha_ok = {
        let mut store = match state.captcha.lock() {
            Ok(store) => store,
            Err(_) => return fail("验证码服务暂不可用"),
        };
        match store.remove(&uuid) {
            None => Err("验证码已失效"),
            Some(entry) if entry.expires_at <= Instant::now() => Err("验证码已过期"),
            Some(entry) if !entry.code.eq_ignore_ascii_case(&code) => Err("验证码错误"),
            Some(_) => Ok(()),
        }
    };
    if let Err(message) = captcha_ok {
        return fail(message);
    }

    let row = match sqlx::query(
        "SELECT user_id, user_name, nick_name, password, status FROM sys_user \
         WHERE tenant_id = $1 AND (user_name = $2 OR phonenumber = $2) AND del_flag = '0' LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&username)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(row) => row,
        Err(err) => return fail(&format!("用户查询失败: {err}")),
    };
    let Some(row) = row else {
        return fail("用户不存在");
    };
    let status: Option<String> = row.try_get("status").ok();
    if status.as_deref().unwrap_or("0") != "0" {
        return fail("用户已被停用");
    }
    let hash: String = row.try_get("password").unwrap_or_default();
    let password_ok = bcrypt::verify(&password, &hash).unwrap_or(false);
    if !password_ok {
        return fail("密码错误");
    }

    let user_id: i64 = row.try_get("user_id").unwrap_or(0);
    let user_name: String = row.try_get("user_name").unwrap_or_default();
    let now = chrono::Utc::now().timestamp() as usize;
    let expire_in = 24 * 3600usize;
    let claims = Claims {
        sub: user_id.to_string(),
        tenant_id: tenant_id.clone(),
        username: user_name.clone(),
        iat: now,
        exp: now + expire_in,
    };
    let token = match encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(jwt_secret().as_bytes()),
    ) {
        Ok(token) => token,
        Err(err) => return fail(&format!("令牌签发失败: {err}")),
    };
    let _ = sqlx::query("UPDATE sys_user SET login_date = now() WHERE user_id = $1")
        .bind(user_id)
        .execute(&state.pool)
        .await;

    ok(json!({
        "access_token": token,
        "refresh_token": "",
        "expire_in": expire_in,
        "refresh_expire_in": 0,
        "client_id": client_id,
        "scope": "openid",
        "openid": "",
    }))
}

async fn logout() -> Json<Value> {
    Json(json!({"code": 200, "msg": "退出成功", "data": null}))
}

/// 登录后菜单骨架（RuoYi `/getRouters` 兼容）。POC 阶段为静态菜单；
/// `sys_menu` 表结构已迁移但尚无业务种子数据，接入权限时改为查表并按角色裁剪。
pub async fn get_routers(headers: HeaderMap) -> Json<Value> {
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(token) = token else {
        return Json(json!({"code": 401, "msg": "未登录"}));
    };
    let mut validation = Validation::default();
    validation.validate_exp = true;
    if decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret().as_bytes()),
        &validation,
    )
    .is_err()
    {
        return Json(json!({"code": 401, "msg": "登录状态已失效"}));
    }
    ok(json!([
        {
            "name": "Index",
            "path": "/index",
            "component": "dashboard/index",
            "meta": {"title": "工作台", "icon": "dashboard"}
        },
        {
            "name": "Material",
            "path": "/erp/bd/material",
            "component": "erp/material/index",
            "meta": {"title": "物料管理", "icon": "material"}
        },
        {
            "name": "SalesOrder",
            "path": "/erp/so/orderheader",
            "component": "erp/order/index",
            "meta": {"title": "销售订单", "icon": "order"}
        },
        {
            "name": "System",
            "path": "/system",
            "component": "system/index",
            "meta": {"title": "系统管理", "icon": "system"}
        }
    ]))
}

pub async fn get_info(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(token) = token else {
        return Json(json!({"code": 401, "msg": "未登录"}));
    };
    let mut validation = Validation::default();
    validation.validate_exp = true;
    let claims = match decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret().as_bytes()),
        &validation,
    ) {
        Ok(data) => data.claims,
        Err(_) => return Json(json!({"code": 401, "msg": "登录状态已失效"})),
    };
    let user_id: i64 = claims.sub.parse().unwrap_or(0);

    let row = match sqlx::query(
        "SELECT user_id, tenant_id, user_name, nick_name, user_type, email, phonenumber, sex, status \
         FROM sys_user WHERE user_id = $1 LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(row) => row,
        Err(err) => return fail(&format!("用户查询失败: {err}")),
    };
    let Some(row) = row else {
        return Json(json!({"code": 401, "msg": "用户不存在"}));
    };
    let user = json!({
        "userId": row.try_get::<i64, _>("user_id").unwrap_or(0),
        "tenantId": row.try_get::<String, _>("tenant_id").unwrap_or_default(),
        "userName": row.try_get::<String, _>("user_name").unwrap_or_default(),
        "nickName": row.try_get::<Option<String>, _>("nick_name").ok().flatten(),
        "userType": row.try_get::<Option<String>, _>("user_type").ok().flatten(),
        "email": row.try_get::<Option<String>, _>("email").ok().flatten(),
        "phonenumber": row.try_get::<Option<String>, _>("phonenumber").ok().flatten(),
        "sex": row.try_get::<Option<String>, _>("sex").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
    });
    ok(json!({
        "user": user,
        "roles": ["admin"],
        "permissions": ["*:*:*"],
    }))
}

const DIGIT_FONT: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
];

fn render_captcha_gif(code: &str) -> Result<Vec<u8>, String> {
    let width = 160u32;
    let height = 60u32;
    let mut img = RgbaImage::from_pixel(width, height, Rgba([8, 18, 38, 255]));
    let noise = Uuid::new_v4().into_bytes();

    // 背景噪点
    for i in 0..220usize {
        let x = (noise[i % 16] as u32 * 37 + i as u32 * 13) % width;
        let y = (noise[(i + 5) % 16] as u32 * 29 + i as u32 * 7) % height;
        let shade = 60 + (noise[(i + 3) % 16] % 90);
        img.put_pixel(x, y, Rgba([shade / 2, shade, shade + 20, 255]));
    }
    // 干扰斜线
    for offset in 0..3u32 {
        let base = noise[(offset + 1) as usize] as u32;
        for x in 0..width {
            let y = (x * (offset + 1) + base) % height;
            img.put_pixel(x, y, Rgba([40, 90, 140, 255]));
        }
    }

    let scale = 5u32;
    for (index, ch) in code.chars().take(4).enumerate() {
        let digit = ch.to_digit(10).unwrap_or(0) as usize;
        let glyph = DIGIT_FONT[digit];
        let origin_x = 18 + index as u32 * 33;
        let jitter = (noise[(index + 7) % 16] % 9) as u32;
        let origin_y = 12 + (jitter % 5);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5u32 {
                if bits & (1 << (4 - col)) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = origin_x + col * scale + dx;
                            let py = origin_y + row as u32 * scale + dy;
                            if px < width && py < height {
                                img.put_pixel(px, py, Rgba([219, 234, 254, 255]));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut gif = Vec::new();
    {
        let mut cursor = Cursor::new(&mut gif);
        let mut encoder = GifEncoder::new(&mut cursor);
        encoder
            .encode_frame(Frame::new(img))
            .map_err(|err| err.to_string())?;
    }
    Ok(gif)
}
