//! 原 Vue 登录页兼容的认证接口（RuoYi 风格响应）。
//! 验证码存内存（单实例 POC）；生产应换 Redis。JWT 密钥读 HEDE_ERP_JWT_SECRET。
//! 所有面向用户的提示文案通过 `hede_ERP_common::i18n` 按请求语言（zh/en/pt/fr/ur/bn）返回。

use std::io::Cursor;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use hede_ERP_common::i18n::{t, Locale};
use image::codecs::gif::GifEncoder;
use image::{Frame, Rgba, RgbaImage};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::cache::{now_ms, CacheStore, SessionInfo, CAPTCHA_PREFIX, LOGIN_GUARD_PREFIX};
use crate::locale;
use crate::routes::AppState;

const LOGIN_FAIL_WINDOW_MS: u64 = 600_000;
const LOGIN_LOCK_MS: u64 = 300_000;
const LOGIN_MAX_FAILS: u32 = 5;

/// 登录失败限流（内存或 Redis 存储，跨实例一致）：10 分钟窗口内连续 5 次密码/账号错误后锁定 5 分钟。
fn guard_key(tenant_id: &str, username: &str) -> String {
    format!("{LOGIN_GUARD_PREFIX}{tenant_id}:{username}")
}

fn guard_state(cache: &CacheStore, key: &str) -> Option<(u32, u64, u64)> {
    let text = cache.get(key)?;
    let value: Value = serde_json::from_str(&text).ok()?;
    Some((
        value.get("fails").and_then(Value::as_u64).unwrap_or(0) as u32,
        value.get("window_start").and_then(Value::as_u64).unwrap_or(0),
        value.get("locked_until").and_then(Value::as_u64).unwrap_or(0),
    ))
}

fn guard_locked(cache: &CacheStore, key: &str) -> bool {
    if let Some((_, _, locked_until)) = guard_state(cache, key) {
        return locked_until > now_ms();
    }
    false
}

fn guard_record_fail(cache: &CacheStore, key: &str) {
    let now = now_ms();
    let (mut fails, mut window_start, _) = guard_state(cache, key).unwrap_or((0, now, 0));
    if now.saturating_sub(window_start) >= LOGIN_FAIL_WINDOW_MS || window_start == 0 {
        fails = 0;
        window_start = now;
    }
    fails += 1;
    let locked_until = if fails >= LOGIN_MAX_FAILS { now + LOGIN_LOCK_MS } else { 0 };
    let value = json!({"fails": fails, "window_start": window_start, "locked_until": locked_until});
    cache.set(key, &value.to_string(), (LOGIN_FAIL_WINDOW_MS + LOGIN_LOCK_MS) / 1000);
}

fn guard_clear(cache: &CacheStore, key: &str) {
    cache.del(key);
}

#[derive(Debug, Deserialize, Default)]
pub struct LangOnly {
    pub lang: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tenant/list", get(tenant_list))
        .route("/code", get(captcha_code))
        .route("/login", post(login))
        .route("/logout", post(logout))
}

fn ok(data: Value) -> Json<Value> {
    Json(json!({"code": 200, "msg": t(Locale::Zh, "ok"), "data": data}))
}

fn ok_l(locale: Locale, data: Value) -> Json<Value> {
    Json(json!({"code": 200, "msg": t(locale, "ok"), "data": data}))
}

fn fail_l(_locale: Locale, message: &str) -> Json<Value> {
    Json(json!({"code": 500, "msg": message}))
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
            "companyName": "hede_ERP 演示租户",
            "domain": null,
        }));
    }
    ok(json!({"tenantEnabled": true, "voList": list}))
}

async fn captcha_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LangOnly>,
) -> Json<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let bytes = Uuid::new_v4().into_bytes();
    let mut code = String::with_capacity(4);
    for index in 0..4 {
        code.push(char::from(b'0' + (bytes[index] % 10)));
    }

    let gif = match render_captcha_gif(&code) {
        Ok(gif) => gif,
        Err(_) => return fail_l(locale, t(locale, "auth.captcha_render")),
    };
    let img = base64::engine::general_purpose::STANDARD.encode(gif);
    let uuid = Uuid::new_v4().simple().to_string();
    state
        .cache
        .set(&format!("{CAPTCHA_PREFIX}{uuid}"), &code, 300);
    let mut data = json!({"captchaEnabled": true, "uuid": uuid, "img": img, "locale": locale.code()});
    if crate::security::env_flag("HEDE_ERP_CAPTCHA_DEBUG") && !crate::security::is_production() {
        data["debugCode"] = json!(code);
    }
    Json(json!({"code": 200, "msg": t(locale, "ok"), "data": data}))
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
pub(crate) struct Claims {
    pub(crate) sub: String,
    pub(crate) tenant_id: String,
    pub(crate) username: String,
    #[serde(default)]
    pub(crate) jti: String,
    pub(crate) iat: usize,
    pub(crate) exp: usize,
}

fn jwt_secret() -> String {
    std::env::var("HEDE_ERP_JWT_SECRET")
        .unwrap_or_else(|_| "hede_ERP-dev-secret-change-me".to_string())
}

/// 写入登录日志（`sys_logininfor`），成功/失败都记录，供「日志审计」页面查询。
async fn record_login(state: &AppState, tenant_id: &str, user_name: &str, ok: bool, msg: &str) {
    let text: String = msg.chars().take(200).collect();
    let tenant = if tenant_id.trim().is_empty() { "000000" } else { tenant_id.trim() };
    let _ = sqlx::query(
        "INSERT INTO sys_logininfor (info_id, tenant_id, user_name, ipaddr, status, msg, login_time) \
         VALUES ((SELECT COALESCE(MAX(info_id), 0) + 1 FROM sys_logininfor), $1, $2, '127.0.0.1', $3, $4, now())",
    )
    .bind(tenant)
    .bind(user_name)
    .bind(if ok { "0" } else { "1" })
    .bind(text)
    .execute(&state.pool)
    .await;
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LangOnly>,
    Json(body): Json<LoginRequest>,
) -> Json<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let tenant_id = body.tenant_id.unwrap_or_default().trim().to_string();
    let username = body.username.unwrap_or_default().trim().to_string();
    let password = body.password.unwrap_or_default();
    let code = body.code.unwrap_or_default().trim().to_string();
    let uuid = body.uuid.unwrap_or_default().trim().to_string();
    let client_id = body
        .client_id
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "hede_ERP-poc".to_string());

    if tenant_id.is_empty() {
        let m = t(locale, "auth.tenant_required");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    if username.is_empty() {
        let m = t(locale, "auth.username_required");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    if password.is_empty() {
        let m = t(locale, "auth.password_required");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    if crate::security::env_flag("HEDE_ERP_DISABLE_DEMO_ACCOUNTS") && password == "admin123" {
        let m = if locale.code().starts_with("en") {
            "Demo account passwords are disabled in this environment"
        } else {
            "当前环境已禁用演示账号默认密码"
        };
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    if code.is_empty() || uuid.is_empty() {
        let m = t(locale, "auth.captcha_required");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }

    let captcha_key = format!("{CAPTCHA_PREFIX}{uuid}");
    let stored_code = state.cache.get(&captcha_key);
    state.cache.del(&captcha_key);
    let captcha_ok = match stored_code {
        None => Err(t(locale, "auth.captcha_invalid")),
        Some(entry) if !entry.eq_ignore_ascii_case(&code) => Err(t(locale, "auth.captcha_wrong")),
        Some(_) => Ok(()),
    };
    if let Err(message) = captcha_ok {
        record_login(&state, &tenant_id, &username, false, message).await;
        return fail_l(locale, message);
    }
    // 登录失败限流：连续失败 5 次后临时锁定 5 分钟
    let guard_store_key = guard_key(&tenant_id, &username);
    if guard_locked(&state.cache, &guard_store_key) {
        let m = t(locale, "auth.too_many_attempts");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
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
        Err(_) => {
            let m = t(locale, "auth.user_query_failed");
            record_login(&state, &tenant_id, &username, false, m).await;
            return fail_l(locale, m);
        }
    };
    let Some(row) = row else {
        guard_record_fail(&state.cache, &guard_store_key);
        let m = t(locale, "auth.user_not_found");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    };
    let status: Option<String> = row.try_get("status").ok();
    if status.as_deref().unwrap_or("0") != "0" {
        let m = t(locale, "auth.user_disabled");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    let hash: String = row.try_get("password").unwrap_or_default();
    let password_ok = bcrypt::verify(&password, &hash).unwrap_or(false);
    if !password_ok {
        guard_record_fail(&state.cache, &guard_store_key);
        let m = t(locale, "auth.password_wrong");
        record_login(&state, &tenant_id, &username, false, m).await;
        return fail_l(locale, m);
    }
    guard_clear(&state.cache, &guard_store_key);

    let user_id: i64 = row.try_get("user_id").unwrap_or(0);
    let user_name: String = row.try_get("user_name").unwrap_or_default();
    let now = chrono::Utc::now().timestamp() as usize;
    let expire_in = 24 * 3600usize;
    let jti = Uuid::new_v4().to_string();
    let claims = Claims {
        sub: user_id.to_string(),
        tenant_id: tenant_id.clone(),
        username: user_name.clone(),
        jti: jti.clone(),
        iat: now,
        exp: now + expire_in,
    };
    let token = match encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(jwt_secret().as_bytes()),
    ) {
        Ok(token) => token,
        Err(_) => return fail_l(locale, t(locale, "auth.token_failed")),
    };
    let _ = sqlx::query("UPDATE sys_user SET login_date = now() WHERE user_id = $1")
        .bind(user_id)
        .execute(&state.pool)
        .await;
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let login_time = chrono::Utc::now().to_rfc3339();
    state.cache.save_session(
        &SessionInfo {
            jti: jti.clone(),
            user_id,
            username: user_name.clone(),
            tenant_id: tenant_id.clone(),
            ip,
            login_time: login_time.clone(),
            last_seen: login_time,
            exp: (now + expire_in) as i64,
        },
        expire_in as u64,
    );
    record_login(&state, &tenant_id, &user_name, true, t(locale, "ok")).await;

    ok_l(
        locale,
        json!({
            "access_token": token,
            "refresh_token": "",
            "expire_in": expire_in,
            "refresh_expire_in": 0,
            "client_id": client_id,
            "scope": "openid",
            "openid": "",
        }),
    )
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LangOnly>,
) -> Json<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    if let Ok(claims) = bearer_claims(&headers) {
        if !claims.jti.is_empty() {
            state.cache.remove_session(&claims.jti);
            let ttl = (claims.exp as i64 - chrono::Utc::now().timestamp()).max(1) as u64;
            state.cache.revoke(&claims.jti, ttl);
        }
    }
    Json(json!({"code": 200, "msg": t(locale, "auth.logout_ok"), "data": null}))
}

pub(crate) fn bearer_claims(headers: &HeaderMap) -> Result<Claims, &'static str> {
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(token) = token else {
        return Err("auth.unauthorized");
    };
    let mut validation = Validation::default();
    validation.validate_exp = true;
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret().as_bytes()),
        &validation,
    )
    .map(|data| data.claims)
    .map_err(|_| "auth.expired")
}

/// 登录后菜单（RuoYi `/getRouters` 兼容）：从 `sys_menu` 读取目录/页面，
/// 标题按请求语言从 `sys_i18n_entry(namespace='menu')` 取译文（缺失回退中文菜单名）。
pub async fn get_routers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LangOnly>,
) -> Json<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let claims = match bearer_claims(&headers) {
        Ok(claims) => claims,
        Err(key) => {
            let code = if key == "auth.unauthorized" { 401 } else { 401 };
            return Json(json!({"code": code, "msg": t(locale, key)}));
        }
    };
    let user_id: i64 = claims.sub.parse().unwrap_or(0);
    let allowed = allowed_menu_ids(&state.pool, user_id).await;

    let rows = match sqlx::query(
        "SELECT m.menu_id, m.parent_id, m.order_num, m.path, m.component, m.menu_type, m.icon, \
                COALESCE(i.text, m.menu_name) AS title \
         FROM sys_menu m \
         LEFT JOIN sys_i18n_entry i ON i.namespace = 'menu' AND i.entity_key = CAST(m.menu_id AS text) AND i.locale = $1 \
         WHERE m.status = '0' AND m.visible = '0' AND m.menu_type IN ('M', 'C') \
         ORDER BY m.parent_id, m.order_num, m.menu_id",
    )
    .bind(locale.code())
    .fetch_all(&state.pool)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return Json(json!({"code": 500, "msg": t(locale, "auth.user_query_failed")})),
    };

    #[derive(Clone)]
    struct MenuRow {
        menu_id: i64,
        parent_id: i64,
        path: String,
        component: String,
        menu_type: String,
        icon: Option<String>,
        title: String,
    }
    let menus: Vec<MenuRow> = rows
        .into_iter()
        .map(|row| MenuRow {
            menu_id: row.try_get::<i64, _>("menu_id").unwrap_or(0),
            parent_id: row.try_get::<Option<i64>, _>("parent_id").ok().flatten().unwrap_or(0),
            path: row.try_get::<String, _>("path").unwrap_or_default(),
            component: row.try_get::<String, _>("component").unwrap_or_default(),
            menu_type: row.try_get::<String, _>("menu_type").unwrap_or_default(),
            icon: row.try_get::<Option<String>, _>("icon").ok().flatten(),
            title: row.try_get::<String, _>("title").unwrap_or_default(),
        })
        .collect();

    let is_allowed = |menu_id: i64| match &allowed {
        None => true,
        Some(set) => set.contains(&menu_id),
    };

    let mut routers: Vec<Value> = Vec::new();
    for menu in menus.iter().filter(|menu| menu.parent_id == 0) {
        let name = format!("Menu{}", menu.menu_id);
        if menu.menu_type == "M" {
            let children: Vec<Value> = menus
                .iter()
                .filter(|child| child.parent_id == menu.menu_id && child.menu_type == "C" && is_allowed(child.menu_id))
                .map(|child| {
                    json!({
                        "name": format!("Menu{}", child.menu_id),
                        "path": child.path,
                        "component": child.component,
                        "meta": {"title": child.title, "icon": child.icon.clone().unwrap_or_default()},
                    })
                })
                .collect();
            if children.is_empty() {
                continue;
            }
            routers.push(json!({
                "name": name,
                "path": menu.path,
                "component": "Layout",
                "redirect": "noRedirect",
                "meta": {"title": menu.title, "icon": menu.icon.clone().unwrap_or_default()},
                "children": children,
            }));
        } else if is_allowed(menu.menu_id) {
            routers.push(json!({
                "name": name,
                "path": menu.path,
                "component": menu.component,
                "meta": {"title": menu.title, "icon": menu.icon.clone().unwrap_or_default()},
            }));
        }
    }
    ok_l(locale, Value::Array(routers))
}

pub async fn get_info(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<Value> {
    let locale = locale::resolve(&headers, None);
    let claims = match bearer_claims(&headers) {
        Ok(claims) => claims,
        Err(key) => {
            return Json(json!({"code": 401, "msg": t(locale, key)}));
        }
    };
    let user_id: i64 = claims.sub.parse().unwrap_or(0);

    let row = match sqlx::query(
        "SELECT user_id, tenant_id, user_name, nick_name, user_type, email, phonenumber, sex, status, lang \
         FROM sys_user WHERE user_id = $1 LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(row) => row,
        Err(_) => return fail_l(locale, t(locale, "auth.user_query_failed")),
    };
    let Some(row) = row else {
        return Json(json!({"code": 401, "msg": t(locale, "auth.user_not_found")}));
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
        "lang": row.try_get::<Option<String>, _>("lang").ok().flatten(),
    });
    let roles = user_roles(&state.pool, user_id).await;
    let is_admin_user = roles.iter().any(|(_, key, _)| key == "admin");
    let role_keys: Vec<String> = roles.iter().map(|(_, key, _)| key.clone()).collect();
    let permissions: Vec<String> = if is_admin_user {
        vec!["*:*:*".to_string()]
    } else {
        let rows = sqlx::query(
            "SELECT DISTINCT m.perms FROM sys_menu m \
             JOIN sys_role_menu rm ON rm.menu_id = m.menu_id \
             JOIN sys_user_role ur ON ur.role_id = rm.role_id \
             JOIN sys_role r ON r.role_id = ur.role_id \
             WHERE ur.user_id = $1 AND r.status = '0' AND r.del_flag = '0' \
               AND m.perms IS NOT NULL AND m.perms <> ''",
        )
        .bind(user_id)
        .fetch_all(&state.pool)
        .await
        .unwrap_or_default();
        rows.into_iter()
            .filter_map(|row| row.try_get::<String, _>("perms").ok())
            .collect()
    };
    ok_l(
        locale,
        json!({
            "user": user,
            "roles": role_keys,
            "roleNames": roles.iter().map(|(_, _, name)| name.clone()).collect::<Vec<_>>(),
            "permissions": permissions,
        }),
    )
}

/// 查询用户启用中的角色：(role_id, role_key, role_name)。
pub async fn user_roles(pool: &sqlx::PgPool, user_id: i64) -> Vec<(i64, String, String)> {
    let rows = sqlx::query(
        "SELECT r.role_id, r.role_key, r.role_name FROM sys_role r \
         JOIN sys_user_role ur ON ur.role_id = r.role_id \
         WHERE ur.user_id = $1 AND r.status = '0' AND r.del_flag = '0' \
         ORDER BY r.role_sort, r.role_id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| {
            let id: i64 = row.try_get("role_id").ok()?;
            let key: String = row.try_get("role_key").ok()?;
            let name: String = row.try_get("role_name").ok()?;
            Some((id, key, name))
        })
        .collect()
}

/// 是否拥有超级管理员角色（role_key = admin）。
pub async fn is_admin(pool: &sqlx::PgPool, user_id: i64) -> bool {
    user_roles(pool, user_id)
        .await
        .iter()
        .any(|(_, key, _)| key == "admin")
}

/// 无角色限制时返回 None（管理员）；否则返回角色被授予的菜单 ID 集合。
pub(crate) async fn allowed_menu_ids(pool: &sqlx::PgPool, user_id: i64) -> Option<std::collections::HashSet<i64>> {
    if is_admin(pool, user_id).await {
        return None;
    }
    let rows = sqlx::query(
        "SELECT DISTINCT rm.menu_id FROM sys_role_menu rm \
         JOIN sys_user_role ur ON ur.role_id = rm.role_id \
         JOIN sys_role r ON r.role_id = ur.role_id \
         WHERE ur.user_id = $1 AND r.status = '0' AND r.del_flag = '0'",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    Some(
        rows.into_iter()
            .filter_map(|row| row.try_get::<i64, _>("menu_id").ok())
            .collect(),
    )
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

    for i in 0..220usize {
        let x = (noise[i % 16] as u32 * 37 + i as u32 * 13) % width;
        let y = (noise[(i + 5) % 16] as u32 * 29 + i as u32 * 7) % height;
        let shade = 60 + (noise[(i + 3) % 16] % 90);
        img.put_pixel(x, y, Rgba([shade / 2, shade, shade + 20, 255]));
    }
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
