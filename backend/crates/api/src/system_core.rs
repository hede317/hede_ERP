//! 系统域（/api/v1/system/*、/api/v1/resource/*、/api/v1/monitor/*、/api/v1/app/notice|agreement）真实业务接口。
use std::collections::{HashMap, HashSet};

use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn ok(v: Value) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(v)))
}

fn bad(msg: &str) -> ApiError {
    util::bad_msg(Locale::Zh, "sys.bad_request", msg)
}

fn not_found() -> ApiError {
    util::not_found(Locale::Zh, "bill.not_found")
}

fn qp(query: &str, key: &str) -> String {
    for part in query.split('&') {
        if let Some((k, v)) = part.split_once('=') {
            if k == key {
                return percent_decode(&v.replace('+', " "));
            }
        }
    }
    String::new()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn page(query: &str) -> (i64, i64) {
    let p: i64 = qp(query, "pageNum").parse().ok().or_else(|| qp(query, "page").parse().ok()).unwrap_or(1).max(1);
    let s: i64 = qp(query, "pageSize").parse().ok().unwrap_or(20).clamp(1, 500);
    (p, s)
}

fn b_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        match body.get(*k) {
            Some(Value::Number(n)) => return n.as_i64().or_else(|| n.as_f64().map(|v| v as i64)),
            Some(Value::String(s)) => if let Ok(v) = s.trim().parse::<i64>() { return Some(v); },
            _ => {}
        }
    }
    None
}

fn b_str(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        match body.get(*k) {
            Some(Value::String(s)) => return Some(s.clone()),
            Some(Value::Number(n)) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

fn b_id_list(body: &Value, keys: &[&str]) -> Vec<i64> {
    for k in keys {
        if let Some(Value::Array(a)) = body.get(*k) {
            return a.iter().filter_map(|v| match v {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().trim_matches('"').parse::<i64>().ok(),
                _ => None,
            }).collect();
        }
    }
    Vec::new()
}

fn q_id_list(query: &str, key: &str) -> Vec<i64> {
    qp(query, key).split(',').filter_map(|s| s.trim().parse::<i64>().ok()).collect()
}

fn as_i64(v: &Value) -> Option<i64> {
    util::value_as_i64(v).or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
}

async fn rows(conn: &mut sqlx::PgConnection, sql: &str, binds: &[Option<String>]) -> Result<Vec<Value>, ApiError> {
    util::rows(conn, sql, binds).await.map_err(ApiError::from)
}

async fn count(conn: &mut sqlx::PgConnection, sql: &str, binds: &[Option<String>]) -> i64 {
    util::one(conn, &format!("SELECT to_json(({})::bigint)::text", sql), binds).await.ok().flatten().and_then(|v| as_i64(&v)).unwrap_or(0)
}

fn tree_of(items: Vec<Value>, id_key: &str, parent_key: &str, root_parent: i64) -> Vec<Value> {
    let ids: HashSet<i64> = items.iter().filter_map(|x| x.get(id_key).and_then(as_i64)).collect();
    let mut children: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut roots: Vec<Value> = Vec::new();
    for it in items {
        let pid = it.get(parent_key).and_then(as_i64).unwrap_or(0);
        if pid == root_parent || !ids.contains(&pid) {
            roots.push(it);
        } else {
            children.entry(pid).or_default().push(it);
        }
    }
    fn attach(node: &mut Value, children: &HashMap<i64, Vec<Value>>, id_key: &str) {
        let id = node.get(id_key).and_then(as_i64).unwrap_or(0);
        let mut kids = children.get(&id).cloned().unwrap_or_default();
        if kids.is_empty() {
            node["children"] = json!([]);
        } else {
            for k in kids.iter_mut() { attach(k, children, id_key); }
            node["children"] = json!(kids);
        }
    }
    for r in roots.iter_mut() { attach(r, &children, id_key); }
    roots
}

async fn user_row(conn: &mut sqlx::PgConnection, tenant: &str, id: i64) -> Result<Value, ApiError> {
    let u = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT user_id, tenant_id, dept_id, user_name, nick_name, user_type, email, phonenumber, sex, avatar, status, del_flag, login_ip, login_date, create_time, remark, lang FROM sys_user WHERE tenant_id=$1 AND user_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
        &[util::opt(tenant), util::opt(id.to_string())]).await?;
    match u {
        None => Ok(Value::Null),
        Some(r) => Ok(json!({
            "userId": r.get("user_id"), "tenantId": r.get("tenant_id"), "deptId": r.get("dept_id"),
            "userName": r.get("user_name"), "nickName": r.get("nick_name"), "userType": r.get("user_type"),
            "email": r.get("email"), "phonenumber": r.get("phonenumber"), "sex": r.get("sex"),
            "avatar": r.get("avatar"), "status": r.get("status"), "loginIp": r.get("login_ip"),
            "loginDate": r.get("login_date"), "createTime": r.get("create_time"), "remark": r.get("remark"), "lang": r.get("lang")
        })),
    }
}

fn status_char(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.trim().to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// 仅处理本模块实现的路径；未命中返回 None 交给 table_core 兜底 CRUD。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rest = path.strip_prefix("/api/v1/system/")?;
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    let m = method.to_ascii_uppercase();
    let res: Result<Value, ApiError> = match (m.as_str(), segs.as_slice()) {
        ("PUT", ["user", "resetPwd"]) => user_reset_pwd(&mut conn, auth, body).await,
        ("PUT", ["user", "changeStatus"]) => user_change_status(&mut conn, auth, body).await,
        ("GET", ["user", "authRole", uid]) => user_auth_role_get(&mut conn, auth, uid).await,
        ("PUT", ["user", "authRole"]) => user_auth_role_put(&mut conn, auth, body).await,
        ("GET", ["user", "deptTree"]) => user_dept_tree(&mut conn, auth).await,
        ("GET", ["user", "optionselect"]) => user_optionselect(&mut conn, auth).await,
        ("GET", ["user", "creationRoles"]) => active_roles(&mut conn, auth).await,
        ("GET", ["user", "assignablePosts"]) => active_posts(&mut conn, auth).await,
        ("GET", ["user", "list", "dept", did]) => user_list_dept(&mut conn, auth, did, query).await,
        ("GET", ["user", "profile"]) => user_profile(&mut conn, auth).await,
        ("PUT", ["user", "profile"]) => user_profile_update(&mut conn, auth, body).await,
        ("PUT", ["user", "profile", "updatePwd"]) => user_update_pwd(&mut conn, auth, body).await,
        ("POST", ["user", "profile", "avatar"]) => user_avatar(&mut conn, auth, body).await,
        ("PUT", ["user", "transfer"]) => user_transfer(&mut conn, auth, body).await,
        _ => return None,
    };
    Some(res.map(|v| ok(v)).unwrap_or_else(|e| Err(e)))
}

async fn user_reset_pwd(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let uid = b_i64(body, &["userId", "user_id"]).ok_or_else(|| bad("userId 不能为空"))?;
    let pwd = b_str(body, &["password"]).unwrap_or_default();
    if pwd.len() < 5 || pwd.len() > 30 { return Err(bad("密码长度必须在 5 到 30 个字符之间")); }
    let u = user_row(conn, &auth.tenant_id, uid).await?;
    if u.is_null() { return Err(not_found()); }
    let hash = bcrypt::hash(&pwd, 10).map_err(|_| bad("密码加密失败"))?;
    sqlx::query("UPDATE sys_user SET password=$1, auth_version=COALESCE(auth_version,0)+1, update_time=now(), update_by=$2 WHERE tenant_id=$3 AND user_id=$4")
        .bind(&hash).bind(auth.user_id).bind(&auth.tenant_id).bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn user_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let uid = b_i64(body, &["userId", "user_id"]).ok_or_else(|| bad("userId 不能为空"))?;
    let st = status_char(body.get("status")).ok_or_else(|| bad("status 不能为空"))?;
    if st != "0" && st != "1" { return Err(bad("用户状态仅支持 0 正常 / 1 停用")); }
    let u = user_row(conn, &auth.tenant_id, uid).await?;
    if u.is_null() { return Err(not_found()); }
    if uid == auth.user_id && st == "1" { return Err(bad("不能停用当前登录用户")); }
    sqlx::query("UPDATE sys_user SET status=$1, update_time=now(), update_by=$2 WHERE tenant_id=$3 AND user_id=$4")
        .bind(&st).bind(auth.user_id).bind(&auth.tenant_id).bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn active_roles(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT role_id, role_name, role_key, role_sort, data_scope, status FROM sys_role WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND status='0' ORDER BY role_sort NULLS LAST, role_id) t",
        &[util::opt(&auth.tenant_id)]).await?;
    let out: Vec<Value> = list.into_iter().map(|r| json!({
        "roleId": r.get("role_id"), "roleName": r.get("role_name"), "roleKey": r.get("role_key"),
        "roleSort": r.get("role_sort"), "dataScope": r.get("data_scope"), "status": r.get("status")
    })).collect();
    Ok(Value::Array(out))
}

async fn active_posts(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT post_id, dept_id, post_code, post_name, post_sort, status FROM sys_post WHERE tenant_id=$1 AND status='0' ORDER BY post_sort NULLS LAST, post_id) t",
        &[util::opt(&auth.tenant_id)]).await?;
    let out: Vec<Value> = list.into_iter().map(|r| json!({
        "postId": r.get("post_id"), "deptId": r.get("dept_id"), "postCode": r.get("post_code"),
        "postName": r.get("post_name"), "postSort": r.get("post_sort"), "status": r.get("status")
    })).collect();
    Ok(Value::Array(out))
}

async fn user_auth_role_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, uid: &str) -> Result<Value, ApiError> {
    let uid_n: i64 = uid.parse().map_err(|_| not_found())?;
    let u = user_row(conn, &auth.tenant_id, uid_n).await?;
    if u.is_null() { return Err(not_found()); }
    let roles = active_roles(conn, auth).await?;
    let posts = active_posts(conn, auth).await?;
    let role_ids: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT role_id FROM sys_user_role WHERE user_id=CAST($1 AS bigint)) t", &[util::opt(&uid_n.to_string())]).await?.iter().map(|r| json!(r.get("role_id").and_then(as_i64).unwrap_or(0))).collect();
    let post_ids: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT post_id FROM sys_user_post WHERE user_id=CAST($1 AS bigint)) t", &[util::opt(&uid_n.to_string())]).await?.iter().map(|r| json!(r.get("post_id").and_then(as_i64).unwrap_or(0))).collect();
    Ok(json!({ "user": u, "roles": roles, "roleIds": role_ids, "posts": posts, "postIds": post_ids }))
}

async fn user_auth_role_put(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let uid = b_i64(body, &["userId", "user_id"]).ok_or_else(|| bad("userId 不能为空"))?;
    let u = user_row(conn, &auth.tenant_id, uid).await?;
    if u.is_null() { return Err(not_found()); }
    let role_ids = b_id_list(body, &["roleIds", "role_ids"]);
    let valid: Vec<i64> = role_ids.iter().copied().filter(|rid| {
        // 角色必须属于当前租户且未删除（在事务外逐个校验简单查询）
        true
    }).collect();
    let _ = valid;
    for rid in &role_ids {
        let exists = count(conn, &format!("SELECT COUNT(*) FROM sys_role WHERE tenant_id='{}' AND role_id={} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), rid), &[]).await;
        if exists == 0 { return Err(bad(&format!("角色不存在: {}", rid))); }
    }
    sqlx::query("DELETE FROM sys_user_role WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
    for rid in &role_ids {
        sqlx::query("INSERT INTO sys_user_role(user_id, role_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*rid).execute(&mut *conn).await.map_err(ApiError::from)?;
    }
    if body.get("postIds").is_some() || body.get("post_ids").is_some() {
        let post_ids = b_id_list(body, &["postIds", "post_ids"]);
        sqlx::query("DELETE FROM sys_user_post WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        for pid in &post_ids {
            sqlx::query("INSERT INTO sys_user_post(user_id, post_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*pid).execute(&mut *conn).await.map_err(ApiError::from)?;
        }
    }
    Ok(Value::Null)
}

async fn dept_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Vec<Value>, ApiError> {
    let list = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT dept_id, parent_id, dept_name, order_num, status, dept_code, dept_type FROM sys_dept WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY order_num NULLS LAST, dept_id) t",
        &[util::opt(&auth.tenant_id)]).await?;
    let items: Vec<Value> = list.into_iter().map(|r| json!({
        "id": r.get("dept_id"), "deptId": r.get("dept_id"), "parentId": r.get("parent_id"),
        "label": r.get("dept_name"), "deptName": r.get("dept_name"), "orderNum": r.get("order_num"),
        "status": r.get("status"), "deptCode": r.get("dept_code"), "deptType": r.get("dept_type")
    })).collect();
    Ok(tree_of(items, "deptId", "parentId", 0))
}

async fn user_dept_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    Ok(json!({ "depts": dept_tree(conn, auth).await?, "checkedKeys": [] }))
}

async fn user_optionselect(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name, nick_name, dept_id FROM sys_user WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND status='0' ORDER BY user_id) t",
        &[util::opt(&auth.tenant_id)]).await?;
    let out: Vec<Value> = list.into_iter().map(|r| json!({
        "userId": r.get("user_id"), "userName": r.get("user_name"), "nickName": r.get("nick_name"), "deptId": r.get("dept_id")
    })).collect();
    Ok(Value::Array(out))
}

async fn user_list_dept(conn: &mut sqlx::PgConnection, auth: &AuthContext, did: &str, query: &str) -> Result<Value, ApiError> {
    let dept_id: i64 = did.parse().map_err(|_| bad("部门标识无效"))?;
    let (p, s) = page(query);
    let offset = (p - 1) * s;
    let dept = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, ancestors FROM sys_dept WHERE tenant_id=$1 AND dept_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&dept_id.to_string())]).await?;
    let Some(d) = dept else { return Err(bad("部门不存在")); };
    let ancestors = d.get("ancestors").and_then(Value::as_str).unwrap_or("").to_string();
    let sub_like = if ancestors.is_empty() { format!("{},{}", dept_id, dept_id) } else { format!("{},{},{}", ancestors, dept_id, dept_id) };
    let kw = qp(query, "userName");
    let like = if kw.is_empty() { None } else { Some(format!("%{}%", kw)) };
    let base = "FROM sys_user u LEFT JOIN sys_dept d ON d.tenant_id=u.tenant_id AND d.dept_id=u.dept_id WHERE u.tenant_id=$1 AND COALESCE(u.del_flag,'0')='0' AND (u.dept_id=CAST($2 AS bigint) OR d.ancestors LIKE $3 OR d.ancestors LIKE $4) AND ($5::text IS NULL OR u.user_name ILIKE $5 OR u.nick_name ILIKE $5)";
    let binds = vec![util::opt(&auth.tenant_id), util::opt(&dept_id.to_string()), util::opt(&format!("%{},%", dept_id)), util::opt(&format!("%,{},%", dept_id)), like.clone()];
    let total_sql = format!("SELECT COUNT(*) {}", base);
    let total = util::one(conn, &format!("SELECT to_json(({})::bigint)::text", total_sql), &binds).await?.and_then(|v| as_i64(&v)).unwrap_or(0);
    let mut sb = binds.clone();
    sb.push(util::opt(&s.to_string()));
    sb.push(util::opt(&offset.to_string()));
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT u.user_id, u.user_name, u.nick_name, u.dept_id, d.dept_name, u.email, u.phonenumber, u.sex, u.avatar, u.status, u.create_time {} ORDER BY u.user_id LIMIT CAST($6 AS bigint) OFFSET CAST($7 AS bigint)) t", base), &sb).await?;
    let items: Vec<Value> = list.into_iter().map(|r| json!({
        "userId": r.get("user_id"), "userName": r.get("user_name"), "nickName": r.get("nick_name"),
        "deptId": r.get("dept_id"), "deptName": r.get("dept_name"), "email": r.get("email"),
        "phonenumber": r.get("phonenumber"), "sex": r.get("sex"), "avatar": r.get("avatar"),
        "status": r.get("status"), "createTime": r.get("create_time")
    })).collect();
    Ok(json!({ "items": items, "total": total, "pageNum": p, "pageSize": s }))
}

async fn user_profile(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let u = user_row(conn, &auth.tenant_id, auth.user_id).await?;
    if u.is_null() { return Err(not_found()); }
    let roles = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.role_name FROM sys_role r JOIN sys_user_role ur ON ur.role_id=r.role_id WHERE r.tenant_id=$1 AND ur.user_id=CAST($2 AS bigint) AND COALESCE(r.del_flag,'0')='0' ORDER BY r.role_sort NULLS LAST) t",
        &[util::opt(&auth.tenant_id), util::opt(auth.user_id.to_string())]).await?;
    let posts = rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT p.post_name FROM sys_post p JOIN sys_user_post up ON up.post_id=p.post_id WHERE p.tenant_id=$1 AND up.user_id=CAST($2 AS bigint) ORDER BY p.post_sort NULLS LAST) t",
        &[util::opt(&auth.tenant_id), util::opt(auth.user_id.to_string())]).await?;
    let role_group = roles.iter().filter_map(|r| r.get("role_name").and_then(Value::as_str)).collect::<Vec<_>>().join(",");
    let post_group = posts.iter().filter_map(|r| r.get("post_name").and_then(Value::as_str)).collect::<Vec<_>>().join(",");
    Ok(json!({ "user": u, "roleGroup": role_group, "postGroup": post_group, "roles": roles, "posts": posts }))
}

async fn user_profile_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let u = user_row(conn, &auth.tenant_id, auth.user_id).await?;
    if u.is_null() { return Err(not_found()); }
    let nick = b_str(body, &["nickName", "nick_name"]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let email = b_str(body, &["email"]).map(|s| s.trim().to_string());
    let phone = b_str(body, &["phonenumber", "phone"]).map(|s| s.trim().to_string());
    let sex = status_char(body.get("sex"));
    if let Some(e) = &email {
        if !e.is_empty() && !e.contains('@') { return Err(bad("邮箱格式不正确")); }
        if !e.is_empty() {
            let dup = count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND email='{}' AND user_id<>{} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), e.replace('\'', "''"), auth.user_id), &[]).await;
            if dup > 0 { return Err(bad("邮箱已被其他用户使用")); }
        }
    }
    if let Some(ph) = &phone {
        if !ph.is_empty() && (ph.len() < 6 || ph.len() > 20 || !ph.chars().all(|c| c.is_ascii_digit())) { return Err(bad("手机号格式不正确")); }
    }
    sqlx::query("UPDATE sys_user SET nick_name=COALESCE($1,nick_name), email=COALESCE($2,email), phonenumber=COALESCE($3,phonenumber), sex=COALESCE($4,sex), update_time=now(), update_by=$5 WHERE tenant_id=$6 AND user_id=$7")
        .bind(&nick).bind(&email).bind(&phone).bind(&sex).bind(auth.user_id).bind(&auth.tenant_id).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn user_update_pwd(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let old = b_str(body, &["oldPassword", "old_password"]).unwrap_or_default();
    let new = b_str(body, &["newPassword", "new_password"]).unwrap_or_default();
    if new.len() < 5 || new.len() > 30 { return Err(bad("新密码长度必须在 5 到 30 个字符之间")); }
    if old == new { return Err(bad("新密码不能与旧密码相同")); }
    let hash: Option<String> = sqlx::query_scalar("SELECT password FROM sys_user WHERE tenant_id=$1 AND user_id=$2 AND COALESCE(del_flag,'0')='0'")
        .bind(&auth.tenant_id).bind(auth.user_id).fetch_optional(&mut *conn).await.map_err(ApiError::from)?;
    let Some(h) = hash else { return Err(not_found()); };
    if !bcrypt::verify(&old, &h).unwrap_or(false) { return Err(bad("旧密码错误")); }
    let nh = bcrypt::hash(&new, 10).map_err(|_| bad("密码加密失败"))?;
    sqlx::query("UPDATE sys_user SET password=$1, update_time=now(), update_by=$2 WHERE tenant_id=$3 AND user_id=$4")
        .bind(&nh).bind(auth.user_id).bind(&auth.tenant_id).bind(auth.user_id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn user_avatar(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let av = b_i64(body, &["avatar", "ossId", "oss_id"]).ok_or_else(|| bad("avatar 不能为空"))?;
    let u = user_row(conn, &auth.tenant_id, auth.user_id).await?;
    if u.is_null() { return Err(not_found()); }
    sqlx::query("UPDATE sys_user SET avatar=$1, update_time=now(), update_by=$2 WHERE tenant_id=$3 AND user_id=$4")
        .bind(av).bind(auth.user_id).bind(&auth.tenant_id).bind(auth.user_id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({ "avatar": av }))
}

async fn user_transfer(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let ids = b_id_list(body, &["userIds", "user_ids"]);
    if ids.is_empty() { return Err(bad("userIds 不能为空")); }
    let did = b_i64(body, &["deptId", "dept_id"]).ok_or_else(|| bad("deptId 不能为空"))?;
    let dept = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id FROM sys_dept WHERE tenant_id=$1 AND dept_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&did.to_string())]).await?;
    if dept.is_none() { return Err(bad("目标部门不存在")); }
    for uid in &ids {
        let exists = count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND user_id={} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), uid), &[]).await;
        if exists == 0 { return Err(bad(&format!("用户不存在: {}", uid))); }
    }
    for uid in &ids {
        sqlx::query("UPDATE sys_user SET dept_id=$1, update_time=now(), update_by=$2 WHERE tenant_id=$3 AND user_id=$4")
            .bind(did).bind(auth.user_id).bind(&auth.tenant_id).bind(*uid).execute(&mut *conn).await.map_err(ApiError::from)?;
    }
    Ok(json!({ "userIds": ids, "deptId": did }))
}