//! 系统域（/api/v1/system/*、/api/v1/resource/*、/api/v1/monitor/*、/api/v1/app/notice|agreement）真实业务接口。
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use sqlx::Row;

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
            let kd = percent_decode(k);
            if kd == key || k == key {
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
    let rest_owned: String;
    let rest = if let Some(r) = path.strip_prefix("/api/v1/system/") {
        r
    } else if path == "/api/v1/app/notice/latest" {
        rest_owned = "app/notice/latest".to_string();
        rest_owned.as_str()
    } else if path == "/api/v1/app/agreement/agreed" {
        rest_owned = "app/agreement/agreed".to_string();
        rest_owned.as_str()
    } else if let Some(tail) = path.strip_prefix("/api/v1/resource/oss/") {
        rest_owned = format!("resource/oss/{}", tail);
        rest_owned.as_str()
    } else if let Some(tail) = path.strip_prefix("/api/v1/monitor/") {
        rest_owned = format!("monitor/{}", tail);
        rest_owned.as_str()
    } else {
        return None;
    };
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
        ("GET", ["user", "list"]) => user_list(&mut conn, auth, query).await,
        ("POST", ["user"]) => user_create(&mut conn, auth, body).await,
        ("PUT", ["user"]) => user_update(&mut conn, auth, body).await,
        ("DELETE", ["user", ids]) => user_delete(&mut conn, auth, ids).await,
        ("GET", ["user", "export"]) | ("POST", ["user", "export"]) => user_export(&mut conn, auth, query).await,
        ("POST", ["user", "importData"]) => user_import(&mut conn, auth, body).await,
        ("POST", ["user", "importTemplate"]) => Ok(json!({
            "fileName": "user_import_template.xlsx",
            "headers": ["userName", "nickName", "password", "deptId", "email", "phonenumber", "sex", "status", "roleIds", "postIds"],
            "sample": {"userName": "zhangsan", "nickName": "张三", "password": "123456", "deptId": 100, "email": "zhangsan@example.com", "phonenumber": "13800000000", "sex": "0", "status": "0", "roleIds": [], "postIds": []}
        })),
        ("GET", ["user", one]) => user_get(&mut conn, auth, one).await,
        ("GET", ["role", "list"]) => role_list(&mut conn, auth, query).await,
        ("POST", ["role", "export"]) => role_export(&mut conn, auth, query).await,
        ("GET", ["role", "optionselect"]) => role_optionselect(&mut conn, auth).await,
        ("PUT", ["role", "changeStatus"]) => role_change_status(&mut conn, auth, body).await,
        ("PUT", ["role", "dataScope"]) => role_data_scope(&mut conn, auth, body).await,
        ("GET", ["role", "menuTree", rid]) => role_menu_tree(&mut conn, auth, rid).await,
        ("GET", ["role", "menuTree"]) => all_menu_tree(&mut conn, auth).await,
        ("GET", ["role", "deptTree", rid]) => role_dept_tree(&mut conn, auth, rid).await,
        ("POST", ["role"]) => role_create(&mut conn, auth, body).await,
        ("PUT", ["role"]) => role_update(&mut conn, auth, body).await,
        ("DELETE", ["role", ids]) => role_delete(&mut conn, auth, ids).await,
        ("GET", ["role", "authUser", "allocatedList"]) => role_auth_users(&mut conn, auth, query, true).await,
        ("GET", ["role", "authUser", "unallocatedList"]) => role_auth_users(&mut conn, auth, query, false).await,
        ("PUT", ["role", "authUser", "cancel"]) => role_auth_cancel(&mut conn, auth, body, false).await,
        ("PUT", ["role", "authUser", "cancelAll"]) => role_auth_cancel(&mut conn, auth, body, true).await,
        ("PUT", ["role", "authUser", "selectAll"]) => role_auth_select_all(&mut conn, auth, body).await,
        ("GET", ["role", rid]) => role_get(&mut conn, auth, rid).await,
        ("GET", ["menu", "treeselect"]) => menu_treeselect(&mut conn, auth).await,
        ("GET", ["menu", "roleMenuTreeselect", rid]) => menu_role_tree(&mut conn, auth, rid).await,
        ("GET", ["menu", "tenantPackageMenuTreeselect", pid]) => menu_package_tree(&mut conn, auth, pid).await,
        ("GET", ["menu", "getRouters"]) => menu_routers(&mut conn, auth).await,
        ("GET", ["menu", "list"]) => menu_list(&mut conn, auth, query).await,
        ("POST", ["menu"]) => menu_create(&mut conn, auth, body).await,
        ("PUT", ["menu"]) => menu_update(&mut conn, auth, body).await,
        ("DELETE", ["menu", "cascade", ids]) => menu_cascade_delete(&mut conn, auth, ids).await,
        ("DELETE", ["menu", ids]) => menu_delete(&mut conn, auth, ids).await,
        ("GET", ["menu", mid]) => menu_get(&mut conn, mid).await,
        ("GET", ["dept", "list"]) => dept_list(&mut conn, auth, query).await,
        ("GET", ["dept", "optionselect"]) => dept_optionselect(&mut conn, auth).await,
        ("GET", ["dept", "parent-options"]) => dept_parent_options(&mut conn, auth).await,
        ("GET", ["dept", did, "move-impact"]) => dept_move_impact(&mut conn, auth, did).await,
        ("POST", ["dept"]) => dept_create(&mut conn, auth, body).await,
        ("PUT", ["dept"]) => dept_update(&mut conn, auth, body).await,
        ("DELETE", ["dept", ids]) => dept_delete(&mut conn, auth, ids).await,
        ("GET", ["dept", did]) => dept_get(&mut conn, auth, did).await,
        ("GET", ["post", "list"]) => post_list(&mut conn, auth, query).await,
        ("POST", ["post", "export"]) => post_export(&mut conn, auth, query).await,
        ("GET", ["post", "optionselect"]) => active_posts(&mut conn, auth).await,
        ("GET", ["post", "deptTree"]) => post_dept_tree(&mut conn, auth).await,
        ("POST", ["post"]) => post_create(&mut conn, auth, body).await,
        ("PUT", ["post"]) => post_update(&mut conn, auth, body).await,
        ("DELETE", ["post", ids]) => post_delete(&mut conn, auth, ids).await,
        ("GET", ["post", pid]) => post_get(&mut conn, auth, pid).await,
        ("GET", ["area", "list"]) => area_list(&mut conn, auth, query).await,
        ("POST", ["area", "export"]) => area_export(&mut conn, auth, query).await,
        ("GET", ["area", "listChildren"]) => area_children(&mut conn, auth, query).await,
        ("GET", ["area", "provinces"]) => area_provinces(&mut conn, auth).await,
        ("GET", ["area", "nextLevel", aid]) => area_next_level(&mut conn, auth, aid).await,
        ("GET", ["area", "list", "exclude", aid]) => area_exclude(&mut conn, auth, aid).await,
        ("GET", ["area", "subtreeIds", aid]) => area_subtree_ids(&mut conn, auth, aid).await,
        ("POST", ["area"]) => area_create(&mut conn, auth, body).await,
        ("PUT", ["area"]) => area_update(&mut conn, auth, body).await,
        ("DELETE", ["area", ids]) => area_delete(&mut conn, auth, ids).await,
        ("GET", ["area", pid]) => area_get(&mut conn, auth, pid).await,
        ("GET", ["dict", "data", "list"]) => dict_data_list(&mut conn, auth, query).await,
        ("POST", ["dict", "data", "export"]) => dict_data_export(&mut conn, auth, query).await,
        ("GET", ["dict", "data", "type", dt]) => dict_data_by_type(&mut conn, auth, dt).await,
        ("POST", ["dict", "data"]) => dict_data_create(&mut conn, auth, body).await,
        ("PUT", ["dict", "data"]) => dict_data_update(&mut conn, auth, body).await,
        ("DELETE", ["dict", "data", ids]) => dict_data_delete(&mut conn, auth, ids).await,
        ("GET", ["dict", "data", code]) => dict_data_get(&mut conn, auth, code).await,
        ("GET", ["dict", "type", "list"]) => dict_type_list(&mut conn, auth, query).await,
        ("POST", ["dict", "type", "export"]) => dict_type_export(&mut conn, auth, query).await,
        ("GET", ["dict", "type", "optionselect"]) => dict_type_optionselect(&mut conn, auth).await,
        ("DELETE", ["dict", "type", "refreshCache"]) => dict_type_refresh(&mut conn, auth).await,
        ("POST", ["dict", "type"]) => dict_type_create(&mut conn, auth, body).await,
        ("PUT", ["dict", "type"]) => dict_type_update(&mut conn, auth, body).await,
        ("DELETE", ["dict", "type", ids]) => dict_type_delete(&mut conn, auth, ids).await,
        ("GET", ["dict", "type", id]) => dict_type_get(&mut conn, auth, id).await,
        ("GET", ["config", "list"]) => config_list(&mut conn, auth, query).await,
        ("POST", ["config", "export"]) => config_export(&mut conn, auth, query).await,
        ("GET", ["config", "configKey", key]) => config_get_by_key(&mut conn, auth, key).await,
        ("PUT", ["config", "updateByKey"]) => config_update_by_key(&mut conn, auth, body).await,
        ("DELETE", ["config", "refreshCache"]) => config_refresh(&mut conn, auth).await,
        ("POST", ["config"]) => config_create(&mut conn, auth, body).await,
        ("PUT", ["config"]) => config_update(&mut conn, auth, body).await,
        ("DELETE", ["config", ids]) => config_delete(&mut conn, auth, ids).await,
        ("GET", ["config", id]) => config_get(&mut conn, auth, id).await,
        ("GET", ["notice", "list"]) => notice_list(&mut conn, auth, query).await,
        ("POST", ["notice"]) => notice_create(&mut conn, auth, body).await,
        ("PUT", ["notice"]) => notice_update(&mut conn, auth, body).await,
        ("DELETE", ["notice", ids]) => notice_delete(&mut conn, auth, ids).await,
        ("GET", ["notice", id]) => notice_get(&mut conn, auth, id).await,
        ("GET", ["app", "notice", "latest"]) => app_notice_latest(&mut conn, auth).await,
        ("GET", ["app", "agreement", "agreed"]) => app_agreement_agreed(&mut conn, auth, query).await,
        ("GET", ["tenant", "list"]) => tenant_list(&mut conn, auth, query).await,
        ("POST", ["tenant", "export"]) => tenant_export(&mut conn, auth, query).await,
        ("PUT", ["tenant", "changeStatus"]) => tenant_change_status(&mut conn, auth, body).await,
        ("GET", ["tenant", "dynamic", "clear"]) => tenant_dynamic_clear(state, auth).await,
        ("GET", ["tenant", "dynamic", tid]) => tenant_dynamic(state, &mut conn, auth, tid).await,
        ("GET", ["tenant", "syncTenantPackage"]) => tenant_sync_package(&mut conn, auth, query).await,
        ("GET", ["tenant", "syncTenantDict"]) => tenant_sync_dict(&mut conn, auth, query).await,
        ("GET", ["tenant", "syncTenantConfig"]) => tenant_sync_config(&mut conn, auth, query).await,
        ("GET", ["tenant", "package", "list"]) => pkg_list(&mut conn, auth, query).await,
        ("GET", ["tenant", "package", "selectList"]) => pkg_select_list(&mut conn, auth).await,
        ("POST", ["tenant", "package", "export"]) => pkg_export(&mut conn, auth, query).await,
        ("PUT", ["tenant", "package", "changeStatus"]) => pkg_change_status(&mut conn, auth, body).await,
        ("POST", ["tenant", "package"]) => pkg_create(&mut conn, auth, body).await,
        ("PUT", ["tenant", "package"]) => pkg_update(&mut conn, auth, body).await,
        ("DELETE", ["tenant", "package", ids]) => pkg_delete(&mut conn, auth, ids).await,
        ("GET", ["tenant", "package", pid]) => pkg_get(&mut conn, auth, pid).await,
        ("POST", ["tenant"]) => tenant_create(&mut conn, auth, body).await,
        ("PUT", ["tenant"]) => tenant_update(&mut conn, auth, body).await,
        ("DELETE", ["tenant", ids]) => tenant_delete(&mut conn, auth, ids).await,
        ("GET", ["tenant", id]) => tenant_get(&mut conn, auth, id).await,
        ("GET", ["client", "list"]) => client_list(&mut conn, auth, query).await,
        ("POST", ["client", "export"]) => client_export(&mut conn, auth, query).await,
        ("PUT", ["client", "changeStatus"]) => client_change_status(&mut conn, auth, body).await,
        ("POST", ["client"]) => client_create(&mut conn, auth, body).await,
        ("PUT", ["client"]) => client_update(&mut conn, auth, body).await,
        ("DELETE", ["client", ids]) => client_delete(&mut conn, auth, ids).await,
        ("GET", ["client", id]) => client_get(&mut conn, auth, id).await,
        ("GET", ["resource", "oss", "config", "list"]) => oss_cfg_list(&mut conn, auth, query).await,
        ("PUT", ["resource", "oss", "config", "changeStatus"]) => oss_cfg_change_status(&mut conn, auth, body).await,
        ("POST", ["resource", "oss", "config"]) => oss_cfg_create(&mut conn, auth, body).await,
        ("PUT", ["resource", "oss", "config"]) => oss_cfg_update(&mut conn, auth, body).await,
        ("DELETE", ["resource", "oss", "config", ids]) => oss_cfg_delete(&mut conn, auth, ids).await,
        ("GET", ["resource", "oss", "config", id]) => oss_cfg_get(&mut conn, auth, id).await,
        ("GET", ["resource", "oss", "list"]) => oss_list(&mut conn, auth, query).await,
        ("GET", ["resource", "oss", "listByIds", ids]) => oss_list_by_ids(&mut conn, auth, ids).await,
        ("POST", ["resource", "oss", "upload"]) => oss_upload(&mut conn, auth, body).await,
        ("GET", ["resource", "oss", "download", id]) => oss_download(&mut conn, auth, id).await,
        ("DELETE", ["resource", "oss", ids]) => oss_delete(&mut conn, auth, ids).await,
        ("GET", ["monitor", "online", "list"]) | ("GET", ["monitor", "online"]) => monitor_online_list(state, auth, query),
        ("DELETE", ["monitor", "online", "myself", token]) => monitor_online_kick(state, auth, token),
        ("DELETE", ["monitor", "online", token]) => monitor_online_kick(state, auth, token),
        ("GET", ["monitor", "operlog", "list"]) => operlog_list(&mut conn, auth, query).await,
        ("POST", ["monitor", "operlog", "export"]) | ("GET", ["monitor", "operlog", "export"]) => operlog_export(&mut conn, auth, query, body).await,
        ("GET", ["monitor", "logininfor", "list"]) => logininfor_list(&mut conn, auth, query).await,
        ("POST", ["monitor", "logininfor", "export"]) | ("GET", ["monitor", "logininfor", "export"]) => logininfor_export(&mut conn, auth, query, body).await,
        ("GET", ["social", "list"]) => social_list(&mut conn, auth).await,
        ("GET", ["runtime", "attestation"]) => runtime_attestation(state, auth, query).await,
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

fn user_is_admin_name(u: &str) -> bool { u == "admin" }

async fn user_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, uid: &str) -> Result<Value, ApiError> {
    let id: i64 = uid.parse().map_err(|_| not_found())?;
    let u = user_row(conn, &auth.tenant_id, id).await?;
    if u.is_null() { return Err(not_found()); }
    let cur_dept = u.get("deptId").and_then(as_i64).unwrap_or(0);
    let mut out = u;
    let dept_name = util::one(conn, "SELECT to_json(d.dept_name)::text FROM sys_dept d WHERE d.tenant_id=$1 AND d.dept_id=CAST($2 AS bigint) LIMIT 1", &[util::opt(&auth.tenant_id), util::opt(cur_dept.to_string())]).await?.and_then(|v| v.as_str().map(str::to_string));
    out["deptName"] = json!(dept_name);
    let roles = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT r.role_id, r.role_name, r.role_key FROM sys_role r JOIN sys_user_role ur ON ur.role_id=r.role_id WHERE r.tenant_id=$1 AND ur.user_id=CAST($2 AS bigint) ORDER BY r.role_sort NULLS LAST, r.role_id) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    let posts = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT p.post_id, p.post_name, p.post_code FROM sys_post p JOIN sys_user_post up ON up.post_id=p.post_id WHERE p.tenant_id=$1 AND up.user_id=CAST($2 AS bigint) ORDER BY p.post_sort NULLS LAST, p.post_id) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    let role_ids: Vec<Value> = roles.iter().map(|r| json!(r.get("role_id").and_then(as_i64).unwrap_or(0))).collect();
    let post_ids: Vec<Value> = posts.iter().map(|r| json!(r.get("post_id").and_then(as_i64).unwrap_or(0))).collect();
    out["roles"] = json!(roles); out["roleIds"] = json!(role_ids);
    out["posts"] = json!(posts); out["postIds"] = json!(post_ids);
    Ok(out)
}

async fn user_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let kw = qp(query, "userName"); let phone = qp(query, "phonenumber"); let status = qp(query, "status");
    let dept_filter: Option<i64> = qp(query, "deptId").trim().parse().ok();
    let mut where_sql = format!("WHERE u.tenant_id='{}' AND COALESCE(u.del_flag,'0')='0' AND u.user_id<>1", auth.tenant_id.replace('\'', "''"));
    if !kw.is_empty() { where_sql.push_str(&format!(" AND (u.user_name ILIKE '%{}%' OR u.nick_name ILIKE '%{}%')", kw.replace('\'', "''"), kw.replace('\'', "''"))); }
    if !phone.is_empty() { where_sql.push_str(&format!(" AND u.phonenumber ILIKE '%{}%'", phone.replace('\'', "''"))); }
    if !status.is_empty() { where_sql.push_str(&format!(" AND u.status='{}'", status.replace('\'', "''"))); }
    if let Some(did) = dept_filter {
        where_sql.push_str(&format!(" AND (u.dept_id={did} OR EXISTS (SELECT 1 FROM sys_dept sd WHERE sd.tenant_id=u.tenant_id AND sd.dept_id=u.dept_id AND (sd.ancestors LIKE '%,{did},%' OR sd.ancestors LIKE '%,{did}' OR sd.ancestors LIKE '{did},%')))"));
    }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_user u {}", where_sql), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT u.user_id, u.user_name, u.nick_name, u.dept_id, d.dept_name, u.email, u.phonenumber, u.sex, u.avatar, u.status, u.create_time, u.remark FROM sys_user u LEFT JOIN sys_dept d ON d.tenant_id=u.tenant_id AND d.dept_id=u.dept_id {} ORDER BY u.user_id LIMIT {s} OFFSET {offset}) t", where_sql), &[]).await?;
    let items: Vec<Value> = list.into_iter().map(|r| json!({
        "userId": r.get("user_id"), "userName": r.get("user_name"), "nickName": r.get("nick_name"),
        "deptId": r.get("dept_id"), "deptName": r.get("dept_name"), "email": r.get("email"),
        "phonenumber": r.get("phonenumber"), "sex": r.get("sex"), "avatar": r.get("avatar"),
        "status": r.get("status"), "createTime": r.get("create_time"), "remark": r.get("remark")
    })).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

fn parse_ids_field(v: Option<&Value>) -> Vec<i64> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| match x {
            Value::Number(n) => n.as_i64(),
            Value::String(st) => st.trim().trim_matches('"').parse().ok(),
            _ => None,
        }).collect(),
        Some(Value::String(st)) => st.split(',').filter_map(|x| x.trim().parse().ok()).collect(),
        _ => Vec::new(),
    }
}

async fn validate_user_refs(conn: &mut sqlx::PgConnection, auth: &AuthContext, dept: Option<i64>, role_ids: &[i64], post_ids: &[i64]) -> Result<(), ApiError> {
    let tenant = auth.tenant_id.replace('\'', "''");
    if let Some(did) = dept {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE tenant_id='{tenant}' AND dept_id={did} AND COALESCE(del_flag,'0')='0'"), &[]).await == 0 {
            return Err(bad(&format!("部门不存在: {did}")));
        }
    }
    for rid in role_ids {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_role WHERE tenant_id='{tenant}' AND role_id={rid} AND COALESCE(del_flag,'0')='0'"), &[]).await == 0 {
            return Err(bad(&format!("角色不存在: {rid}")));
        }
    }
    for pid in post_ids {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_post WHERE tenant_id='{tenant}' AND post_id={pid}"), &[]).await == 0 {
            return Err(bad(&format!("岗位不存在: {pid}")));
        }
    }
    Ok(())
}

async fn user_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let uname = b_str(body, &["userName", "user_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let nick = b_str(body, &["nickName", "nick_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let pwd = b_str(body, &["password"]).unwrap_or_default();
    if uname.is_empty() { return Err(bad("userName 不能为空")); }
    if !uname.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') { return Err(bad("userName 仅允许字母、数字、下划线和点")); }
    if nick.is_empty() { return Err(bad("nickName 不能为空")); }
    if pwd.len() < 5 || pwd.len() > 30 { return Err(bad("密码长度必须在 5 到 30 个字符之间")); }
    let dept: Option<i64> = b_i64(body, &["deptId", "dept_id"]);
    let role_ids = parse_ids_field(body.get("roleIds").or_else(|| body.get("role_ids")));
    let post_ids = parse_ids_field(body.get("postIds").or_else(|| body.get("post_ids")));
    validate_user_refs(conn, auth, dept, &role_ids, &post_ids).await?;
    if count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND user_name='{}' AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), uname.replace('\'', "''")), &[]).await > 0 {
        return Err(bad("登录账号已存在"));
    }
    let email = b_str(body, &["email"]).unwrap_or_default();
    if !email.is_empty() && !email.contains('@') { return Err(bad("邮箱格式不正确")); }
    let phone = b_str(body, &["phonenumber", "phone"]).unwrap_or_default();
    let sex = status_char(body.get("sex")).unwrap_or_else(|| "0".to_string());
    let status = status_char(body.get("status")).unwrap_or_else(|| "0".to_string());
    if status != "0" && status != "1" { return Err(bad("用户状态仅支持 0 正常 / 1 停用")); }
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let hash = bcrypt::hash(&pwd, 10).map_err(|_| bad("密码加密失败"))?;
    let uid: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(user_id),0)+1 FROM sys_user").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_user(user_id, tenant_id, dept_id, user_name, nick_name, user_type, email, phonenumber, sex, avatar, password, status, del_flag, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,'sys_user',$6,$7,$8,0,$9,$10,'0',$11,now(),$11,now(),$12)")
        .bind(uid).bind(&auth.tenant_id).bind(dept).bind(&uname).bind(&nick).bind(&email).bind(&phone).bind(&sex).bind(&hash).bind(&status).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    for rid in &role_ids { sqlx::query("INSERT INTO sys_user_role(user_id, role_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*rid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    for pid in &post_ids { sqlx::query("INSERT INTO sys_user_post(user_id, post_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*pid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    Ok(json!({"userId": uid}))
}

async fn user_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let uid = b_i64(body, &["userId", "user_id"]).ok_or_else(|| bad("userId 不能为空"))?;
    let cur = user_row(conn, &auth.tenant_id, uid).await?;
    if cur.is_null() { return Err(not_found()); }
    let uname = b_str(body, &["userName", "user_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(un) = &uname {
        if user_is_admin_name(un) && cur.get("userName").and_then(Value::as_str) != Some("admin") { return Err(bad("不能使用系统管理员账号名")); }
        let dup = count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND user_name='{}' AND user_id<>{uid} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), un.replace('\'', "''")), &[]).await;
        if dup > 0 { return Err(bad("登录账号已存在")); }
    }
    let nick = b_str(body, &["nickName", "nick_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let email = b_str(body, &["email"]).map(|x| x.trim().to_string());
    if let Some(e) = &email {
        if !e.is_empty() && !e.contains('@') { return Err(bad("邮箱格式不正确")); }
    }
    let phone = b_str(body, &["phonenumber", "phone"]).map(|x| x.trim().to_string());
    let sex = status_char(body.get("sex"));
    let status = status_char(body.get("status"));
    if let Some(st) = &status { if st != "0" && st != "1" { return Err(bad("用户状态仅支持 0 正常 / 1 停用")); } }
    let dept = b_i64(body, &["deptId", "dept_id"]);
    let role_ids = parse_ids_field(body.get("roleIds").or_else(|| body.get("role_ids")));
    let post_ids = parse_ids_field(body.get("postIds").or_else(|| body.get("post_ids")));
    validate_user_refs(conn, auth, dept, &role_ids, &post_ids).await?;
    let remark = b_str(body, &["remark"]);
    let pwd = b_str(body, &["password"]).filter(|x| !x.is_empty());
    if let Some(pw) = &pwd { if pw.len() < 5 || pw.len() > 30 { return Err(bad("密码长度必须在 5 到 30 个字符之间")); } }
    let hash = match &pwd { Some(pw) => Some(bcrypt::hash(pw, 10).map_err(|_| bad("密码加密失败"))?), None => None };
    sqlx::query("UPDATE sys_user SET user_name=COALESCE($1,user_name), nick_name=COALESCE($2,nick_name), dept_id=COALESCE($3,dept_id), email=COALESCE($4,email), phonenumber=COALESCE($5,phonenumber), sex=COALESCE($6,sex), status=COALESCE($7,status), remark=COALESCE($8,remark), password=COALESCE($9,password), auth_version=CASE WHEN $9 IS NULL THEN auth_version ELSE COALESCE(auth_version,0)+1 END, update_by=$10, update_time=now() WHERE tenant_id=$11 AND user_id=$12")
        .bind(&uname).bind(&nick).bind(dept).bind(&email).bind(&phone).bind(&sex).bind(&status).bind(&remark).bind(&hash).bind(auth.user_id).bind(&auth.tenant_id).bind(uid)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    if body.get("roleIds").is_some() || body.get("role_ids").is_some() {
        sqlx::query("DELETE FROM sys_user_role WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        for rid in &role_ids { sqlx::query("INSERT INTO sys_user_role(user_id, role_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*rid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    }
    if body.get("postIds").is_some() || body.get("post_ids").is_some() {
        sqlx::query("DELETE FROM sys_user_post WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        for pid in &post_ids { sqlx::query("INSERT INTO sys_user_post(user_id, post_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(uid).bind(*pid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    }
    Ok(Value::Null)
}

async fn user_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("用户ID无效")); }
    if list.contains(&1) { return Err(bad("不允许删除系统管理员")); }
    if list.contains(&auth.user_id) { return Err(bad("不能删除当前登录用户")); }
    let mut deleted = 0i64;
    for uid in list {
        let n = count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND user_id={uid} AND COALESCE(del_flag,'0')='0' AND user_id<>1", auth.tenant_id.replace('\'', "''")), &[]).await;
        if n == 0 { continue; }
        sqlx::query("UPDATE sys_user SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE tenant_id=$2 AND user_id=$3")
            .bind(auth.user_id).bind(&auth.tenant_id).bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        sqlx::query("DELETE FROM sys_user_role WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        sqlx::query("DELETE FROM sys_user_post WHERE user_id=$1").bind(uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        deleted += 1;
    }
    Ok(json!({"deleted": deleted}))
}

async fn user_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let clean = format!("{}&pageSize=500&pageNum=1", kept.join("&"));
    let v = user_list(conn, auth, &clean).await?;
    let items = v.get("items").cloned().unwrap_or(json!([]));
    let total = items.as_array().map(|a| a.len()).unwrap_or(0);
    Ok(json!({"fileName": "user_export.json", "contentType": "application/json", "total": total, "rows": items, "columns": ["userId","userName","nickName","deptId","deptName","email","phonenumber","sex","status","createTime"]}))
}

async fn user_import(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let list = match body.get("users").or_else(|| body.get("data")).or_else(|| body.get("rows")) {
        Some(Value::Array(a)) => a.clone(),
        _ => return Err(bad("users 数组不能为空")),
    };
    if list.is_empty() { return Err(bad("导入数据不能为空")); }
    let mut success = 0i64; let mut failed: Vec<Value> = Vec::new(); let mut created_ids: Vec<i64> = Vec::new();
    for item in list {
        match user_create(conn, auth, &item).await {
            Ok(v) => { success += 1; created_ids.push(v.get("userId").and_then(as_i64).unwrap_or(0)); }
            Err(e) => {
                let msg = crate::error::error_message(&e.0).chars().take(200).collect::<String>();
                let uname = b_str(&item, &["userName", "user_name"]).unwrap_or_default();
                failed.push(json!({"userName": uname, "message": msg}));
            }
        }
    }
    Ok(json!({"success": success, "failedCount": failed.len(), "failed": failed, "userIds": created_ids}))
}


async fn all_menus(conn: &mut sqlx::PgConnection, _auth: &AuthContext) -> Result<Vec<Value>, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, remark FROM sys_menu ORDER BY parent_id, order_num NULLS LAST, menu_id) t", &[]).await?;
    Ok(list.into_iter().map(|r| json!({
        "menuId": r.get("menu_id"), "menuName": r.get("menu_name"), "parentId": r.get("parent_id"),
        "orderNum": r.get("order_num"), "path": r.get("path"), "component": r.get("component"),
        "query": r.get("query_param"), "isFrame": r.get("is_frame"), "isCache": r.get("is_cache"),
        "menuType": r.get("menu_type"), "visible": r.get("visible"), "status": r.get("status"),
        "perms": r.get("perms"), "icon": r.get("icon"), "remark": r.get("remark")
    })).collect())
}

fn menu_tree(conn_menus: Vec<Value>) -> Vec<Value> {
    tree_of(conn_menus, "menuId", "parentId", 0)
}

async fn role_row(conn: &mut sqlx::PgConnection, tenant: &str, rid: i64) -> Result<Value, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT role_id, tenant_id, role_name, role_key, role_sort, data_scope, menu_check_strictly, dept_check_strictly, status, del_flag, create_by, create_time, update_by, update_time, remark FROM sys_role WHERE tenant_id=$1 AND role_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(tenant), util::opt(rid.to_string())]).await?;
    match r {
        None => Ok(Value::Null),
        Some(x) => Ok(json!({
            "roleId": x.get("role_id"), "tenantId": x.get("tenant_id"), "roleName": x.get("role_name"),
            "roleKey": x.get("role_key"), "roleSort": x.get("role_sort"), "dataScope": x.get("data_scope"),
            "menuCheckStrictly": x.get("menu_check_strictly").and_then(as_i64) == Some(1), "deptCheckStrictly": x.get("dept_check_strictly").and_then(as_i64) == Some(1),
            "status": x.get("status"), "createBy": x.get("create_by"), "createTime": x.get("create_time"),
            "updateBy": x.get("update_by"), "updateTime": x.get("update_time"), "remark": x.get("remark")
        })),
    }
}

async fn role_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let mut w = format!("WHERE tenant_id='{}' AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"));
    for (key, col) in [("roleName", "role_name"), ("roleKey", "role_key"), ("status", "status")] {
        let val = qp(query, key);
        if !val.is_empty() {
            let esc = val.replace('\'', "''");
            if key == "status" { w.push_str(&format!(" AND {col}='{esc}'")); }
            else { w.push_str(&format!(" AND {col} ILIKE '%{esc}%'")); }
        }
    }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_role {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT role_id, role_name, role_key, role_sort, data_scope, menu_check_strictly, dept_check_strictly, status, create_time, remark FROM sys_role {} ORDER BY role_sort NULLS LAST, role_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.into_iter().map(|x| json!({
        "roleId": x.get("role_id"), "roleName": x.get("role_name"), "roleKey": x.get("role_key"),
        "roleSort": x.get("role_sort"), "dataScope": x.get("data_scope"),
        "menuCheckStrictly": x.get("menu_check_strictly").and_then(as_i64) == Some(1), "deptCheckStrictly": x.get("dept_check_strictly").and_then(as_i64) == Some(1),
        "status": x.get("status"), "createTime": x.get("create_time"), "remark": x.get("remark")
    })).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn role_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let v = role_list(conn, auth, &format!("{}&pageSize=500&pageNum=1", kept.join("&"))).await?;
    let items = v.get("items").cloned().unwrap_or(json!([]));
    let total = items.as_array().map(|a| a.len()).unwrap_or(0);
    Ok(json!({"fileName": "role_export.json", "contentType": "application/json", "total": total, "rows": items, "columns": ["roleId","roleName","roleKey","roleSort","dataScope","status","createTime"]}))
}

async fn role_optionselect(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT role_id, role_name, role_key, role_sort, status FROM sys_role WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND status='0' ORDER BY role_sort NULLS LAST, role_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let out: Vec<Value> = list.into_iter().map(|x| json!({"roleId": x.get("role_id"), "roleName": x.get("role_name"), "roleKey": x.get("role_key"), "roleSort": x.get("role_sort"), "status": x.get("status")})).collect();
    Ok(Value::Array(out))
}

async fn role_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str) -> Result<Value, ApiError> {
    let id: i64 = rid.parse().map_err(|_| not_found())?;
    let r = role_row(conn, &auth.tenant_id, id).await?;
    if r.is_null() { return Err(not_found()); }
    let mut out = r;
    let menu_ids: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id FROM sys_role_menu WHERE role_id=CAST($1 AS bigint) ORDER BY menu_id) t", &[util::opt(id.to_string())]).await?.iter().map(|x| json!(x.get("menu_id").and_then(as_i64).unwrap_or(0))).collect();
    let dept_ids: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id FROM sys_role_dept WHERE role_id=CAST($1 AS bigint) ORDER BY dept_id) t", &[util::opt(id.to_string())]).await?.iter().map(|x| json!(x.get("dept_id").and_then(as_i64).unwrap_or(0))).collect();
    out["menuIds"] = json!(menu_ids); out["deptIds"] = json!(dept_ids);
    Ok(out)
}

async fn role_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["roleName", "role_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let key = b_str(body, &["roleKey", "role_key"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("roleName 不能为空")); }
    if key.is_empty() { return Err(bad("roleKey 不能为空")); }
    if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-') { return Err(bad("roleKey 仅允许字母、数字、冒号、下划线")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    if count(conn, &format!("SELECT COUNT(*) FROM sys_role WHERE tenant_id='{tenant}' AND (role_name='{}' OR role_key='{}') AND COALESCE(del_flag,'0')='0'", name.replace('\'', "''"), key.replace('\'', "''")), &[]).await > 0 {
        return Err(bad("角色名称或权限字符已存在"));
    }
    let sort = b_i64(body, &["roleSort", "role_sort"]).unwrap_or(0);
    let data_scope = b_str(body, &["dataScope", "data_scope"]).unwrap_or_else(|| "1".to_string());
    if !["1", "2", "3", "4", "5"].contains(&data_scope.as_str()) { return Err(bad("数据范围取值必须为 1-5")); }
    let status = status_char(body.get("status")).unwrap_or_else(|| "0".to_string());
    if status != "0" && status != "1" { return Err(bad("角色状态仅支持 0 正常 / 1 停用")); }
    let mc = body.get("menuCheckStrictly").and_then(Value::as_bool).unwrap_or(true);
    let dc = body.get("deptCheckStrictly").and_then(Value::as_bool).unwrap_or(true);
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let menu_ids = parse_ids_field(body.get("menuIds").or_else(|| body.get("menu_ids")));
    let dept_ids = parse_ids_field(body.get("deptIds").or_else(|| body.get("dept_ids")));
    validate_menu_dept_ids(conn, &auth.tenant_id, &menu_ids, &dept_ids).await?;
    let rid: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(role_id),0)+1 FROM sys_role").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_role(role_id, tenant_id, role_name, role_key, role_sort, data_scope, menu_check_strictly, dept_check_strictly, status, del_flag, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'0',$10,now(),$10,now(),$11)")
        .bind(rid).bind(&auth.tenant_id).bind(&name).bind(&key).bind(sort as i32).bind(&data_scope).bind(if mc { 1i16 } else { 0i16 }).bind(if dc { 1i16 } else { 0i16 }).bind(&status).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    for mid in &menu_ids { sqlx::query("INSERT INTO sys_role_menu(role_id, menu_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(rid).bind(*mid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    for did in &dept_ids { sqlx::query("INSERT INTO sys_role_dept(role_id, dept_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(rid).bind(*did).execute(&mut *conn).await.map_err(ApiError::from)?; }
    Ok(json!({"roleId": rid}))
}

async fn validate_menu_dept_ids(conn: &mut sqlx::PgConnection, tenant: &str, menu_ids: &[i64], dept_ids: &[i64]) -> Result<(), ApiError> {
    let t = tenant.replace('\'', "''");
    for mid in menu_ids {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_menu WHERE menu_id={mid}"), &[]).await == 0 { return Err(bad(&format!("菜单不存在: {mid}"))); }
    }
    for did in dept_ids {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE tenant_id='{t}' AND dept_id={did} AND COALESCE(del_flag,'0')='0'"), &[]).await == 0 { return Err(bad(&format!("部门不存在: {did}"))); }
    }
    Ok(())
}

async fn role_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let rid = b_i64(body, &["roleId", "role_id"]).ok_or_else(|| bad("roleId 不能为空"))?;
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    let name = b_str(body, &["roleName", "role_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let key = b_str(body, &["roleKey", "role_key"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let tenant = auth.tenant_id.replace('\'', "''");
    if cur.get("roleKey").and_then(Value::as_str) == Some("admin") {
        if let Some(k) = &key { if k != "admin" { return Err(bad("内置管理员角色权限字符不可修改")); } }
        if let Some(n) = &name { if n != cur.get("roleName").and_then(Value::as_str).unwrap_or("") { return Err(bad("内置管理员角色名称不可修改")); } }
    }
    if let Some(n) = &name {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_role WHERE tenant_id='{tenant}' AND role_name='{}' AND role_id<>{rid} AND COALESCE(del_flag,'0')='0'", n.replace('\'', "''")), &[]).await > 0 { return Err(bad("角色名称已存在")); }
    }
    if let Some(k) = &key {
        if !k.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-') { return Err(bad("roleKey 格式不正确")); }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_role WHERE tenant_id='{tenant}' AND role_key='{}' AND role_id<>{rid} AND COALESCE(del_flag,'0')='0'", k.replace('\'', "''")), &[]).await > 0 { return Err(bad("角色权限字符已存在")); }
    }
    let sort = b_i64(body, &["roleSort", "role_sort"]);
    let data_scope = b_str(body, &["dataScope", "data_scope"]);
    if let Some(ds) = &data_scope { if !["1","2","3","4","5"].contains(&ds.as_str()) { return Err(bad("数据范围取值必须为 1-5")); } }
    let status = status_char(body.get("status"));
    if let Some(st) = &status { if st != "0" && st != "1" { return Err(bad("角色状态仅支持 0 正常 / 1 停用")); } }
    let mc = body.get("menuCheckStrictly").and_then(Value::as_bool);
    let dc = body.get("deptCheckStrictly").and_then(Value::as_bool);
    let remark = b_str(body, &["remark"]);
    let menu_ids = parse_ids_field(body.get("menuIds").or_else(|| body.get("menu_ids")));
    let dept_ids = parse_ids_field(body.get("deptIds").or_else(|| body.get("dept_ids")));
    validate_menu_dept_ids(conn, &auth.tenant_id, &menu_ids, &dept_ids).await?;
    sqlx::query("UPDATE sys_role SET role_name=COALESCE($1,role_name), role_key=COALESCE($2,role_key), role_sort=COALESCE($3,role_sort), data_scope=COALESCE($4,data_scope), menu_check_strictly=COALESCE($5,menu_check_strictly), dept_check_strictly=COALESCE($6,dept_check_strictly), status=COALESCE($7,status), remark=COALESCE($8,remark), update_by=$9, update_time=now() WHERE tenant_id=$10 AND role_id=$11")
        .bind(&name).bind(&key).bind(sort.map(|x| x as i32)).bind(&data_scope).bind(mc.map(|v| if v { 1i16 } else { 0i16 })).bind(dc.map(|v| if v { 1i16 } else { 0i16 })).bind(&status).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(rid)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    if body.get("menuIds").is_some() || body.get("menu_ids").is_some() {
        sqlx::query("DELETE FROM sys_role_menu WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        for mid in &menu_ids { sqlx::query("INSERT INTO sys_role_menu(role_id, menu_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(rid).bind(*mid).execute(&mut *conn).await.map_err(ApiError::from)?; }
    }
    if body.get("deptIds").is_some() || body.get("dept_ids").is_some() {
        sqlx::query("DELETE FROM sys_role_dept WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        for did in &dept_ids { sqlx::query("INSERT INTO sys_role_dept(role_id, dept_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(rid).bind(*did).execute(&mut *conn).await.map_err(ApiError::from)?; }
    }
    Ok(Value::Null)
}

async fn role_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let rid = b_i64(body, &["roleId", "role_id"]).ok_or_else(|| bad("roleId 不能为空"))?;
    let st = status_char(body.get("status")).ok_or_else(|| bad("status 不能为空"))?;
    if st != "0" && st != "1" { return Err(bad("角色状态仅支持 0 正常 / 1 停用")); }
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    if st == "1" && cur.get("roleKey").and_then(Value::as_str) == Some("admin") { return Err(bad("不允许停用内置管理员角色")); }
    sqlx::query("UPDATE sys_role SET status=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND role_id=$4")
        .bind(&st).bind(auth.user_id).bind(&auth.tenant_id).bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn role_data_scope(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let rid = b_i64(body, &["roleId", "role_id"]).ok_or_else(|| bad("roleId 不能为空"))?;
    let ds = b_str(body, &["dataScope", "data_scope"]).ok_or_else(|| bad("dataScope 不能为空"))?;
    if !["1","2","3","4","5"].contains(&ds.as_str()) { return Err(bad("数据范围取值必须为 1-5")); }
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    if cur.get("roleKey").and_then(Value::as_str) == Some("admin") && ds != "1" { return Err(bad("管理员角色数据范围固定为全部数据")); }
    let dept_ids = parse_ids_field(body.get("deptIds").or_else(|| body.get("dept_ids")));
    validate_menu_dept_ids(conn, &auth.tenant_id, &[], &dept_ids).await?;
    sqlx::query("UPDATE sys_role SET data_scope=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND role_id=$4")
        .bind(&ds).bind(auth.user_id).bind(&auth.tenant_id).bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("DELETE FROM sys_role_dept WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
    if ds == "2" {
        for did in &dept_ids { sqlx::query("INSERT INTO sys_role_dept(role_id, dept_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(rid).bind(*did).execute(&mut *conn).await.map_err(ApiError::from)?; }
    }
    Ok(Value::Null)
}

async fn role_menu_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str) -> Result<Value, ApiError> {
    let id: i64 = rid.parse().map_err(|_| not_found())?;
    let cur = role_row(conn, &auth.tenant_id, id).await?;
    if cur.is_null() { return Err(not_found()); }
    let menus = menu_tree(all_menus(conn, auth).await?);
    let checked: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id FROM sys_role_menu WHERE role_id=CAST($1 AS bigint) ORDER BY menu_id) t", &[util::opt(id.to_string())]).await?.iter().map(|x| json!(x.get("menu_id").and_then(as_i64).unwrap_or(0))).collect();
    Ok(json!({"menus": menus, "checkedKeys": checked}))
}

async fn all_menu_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    Ok(json!({"menus": menu_tree(all_menus(conn, auth).await?)}))
}

async fn role_dept_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str) -> Result<Value, ApiError> {
    let id: i64 = rid.parse().map_err(|_| not_found())?;
    let cur = role_row(conn, &auth.tenant_id, id).await?;
    if cur.is_null() { return Err(not_found()); }
    let checked: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id FROM sys_role_dept WHERE role_id=CAST($1 AS bigint) ORDER BY dept_id) t", &[util::opt(id.to_string())]).await?.iter().map(|x| json!(x.get("dept_id").and_then(as_i64).unwrap_or(0))).collect();
    Ok(json!({"depts": dept_tree(conn, auth).await?, "checkedKeys": checked}))
}

async fn role_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("角色ID无效")); }
    let mut deleted = 0i64;
    for rid in list {
        let cur = role_row(conn, &auth.tenant_id, rid).await?;
        if cur.is_null() { continue; }
        if cur.get("roleKey").and_then(Value::as_str) == Some("admin") || rid == 1 { return Err(bad("不允许删除内置管理员角色")); }
        sqlx::query("UPDATE sys_role SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE tenant_id=$2 AND role_id=$3")
            .bind(auth.user_id).bind(&auth.tenant_id).bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        sqlx::query("DELETE FROM sys_role_menu WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        sqlx::query("DELETE FROM sys_role_dept WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        sqlx::query("DELETE FROM sys_user_role WHERE role_id=$1").bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        deleted += 1;
    }
    Ok(json!({"deleted": deleted}))
}


async fn role_auth_users(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str, allocated: bool) -> Result<Value, ApiError> {
    let rid: i64 = qp(query, "roleId").parse().map_err(|_| bad("roleId 不能为空"))?;
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    let (p, s) = page(query); let offset = (p - 1) * s;
    let kw = qp(query, "userName"); let phone = qp(query, "phonenumber");
    let mut w = format!("WHERE u.tenant_id='{}' AND COALESCE(u.del_flag,'0')='0' AND u.user_id<>1", auth.tenant_id.replace('\'', "''"));
    if allocated {
        w.push_str(&format!(" AND EXISTS (SELECT 1 FROM sys_user_role ur WHERE ur.user_id=u.user_id AND ur.role_id={rid})"));
    } else {
        w.push_str(&format!(" AND NOT EXISTS (SELECT 1 FROM sys_user_role ur WHERE ur.user_id=u.user_id AND ur.role_id={rid})"));
    }
    if !kw.is_empty() {
        let e = kw.replace('\'', "''");
        w.push_str(&format!(" AND (u.user_name ILIKE '%{e}%' OR u.nick_name ILIKE '%{e}%')"));
    }
    if !phone.is_empty() { w.push_str(&format!(" AND u.phonenumber ILIKE '%{}%'", phone.replace('\'', "''"))); }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_user u {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT u.user_id, u.user_name, u.nick_name, u.dept_id, d.dept_name, u.email, u.phonenumber, u.sex, u.status, u.create_time FROM sys_user u LEFT JOIN sys_dept d ON d.tenant_id=u.tenant_id AND d.dept_id=u.dept_id {} ORDER BY u.user_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.into_iter().map(|x| json!({
        "userId": x.get("user_id"), "userName": x.get("user_name"), "nickName": x.get("nick_name"),
        "deptId": x.get("dept_id"), "deptName": x.get("dept_name"), "email": x.get("email"),
        "phonenumber": x.get("phonenumber"), "sex": x.get("sex"), "status": x.get("status"), "createTime": x.get("create_time")
    })).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s, "roleId": rid}))
}

async fn role_auth_cancel(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value, is_all: bool) -> Result<Value, ApiError> {
    let rid = b_i64(body, &["roleId", "role_id"]).ok_or_else(|| bad("roleId 不能为空"))?;
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    let mut ids = parse_ids_field(body.get("userIds").or_else(|| body.get("user_ids")));
    if !is_all {
        if let Some(uid) = b_i64(body, &["userId", "user_id"]) { ids.push(uid); }
    }
    ids.sort_unstable(); ids.dedup();
    if ids.is_empty() {
        if is_all { return Err(bad("userIds 不能为空")); }
        return Err(bad("userId 不能为空"));
    }
    let mut removed = 0u64;
    for uid in &ids {
        let res = sqlx::query("DELETE FROM sys_user_role WHERE role_id=$1 AND user_id=$2").bind(rid).bind(*uid).execute(&mut *conn).await.map_err(ApiError::from)?;
        removed += res.rows_affected();
    }
    Ok(json!({"roleId": rid, "removed": removed}))
}

async fn role_auth_select_all(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let rid = b_i64(body, &["roleId", "role_id"]).ok_or_else(|| bad("roleId 不能为空"))?;
    let cur = role_row(conn, &auth.tenant_id, rid).await?;
    if cur.is_null() { return Err(not_found()); }
    let mut ids = parse_ids_field(body.get("userIds").or_else(|| body.get("user_ids")));
    ids.sort_unstable(); ids.dedup();
    if ids.is_empty() { return Err(bad("userIds 不能为空")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    for uid in &ids {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{tenant}' AND user_id={uid} AND COALESCE(del_flag,'0')='0'"), &[]).await == 0 {
            return Err(bad(&format!("用户不存在: {uid}")));
        }
    }
    let mut inserted = 0u64;
    for uid in &ids {
        let res = sqlx::query("INSERT INTO sys_user_role(user_id, role_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(*uid).bind(rid).execute(&mut *conn).await.map_err(ApiError::from)?;
        inserted += res.rows_affected();
    }
    Ok(json!({"roleId": rid, "inserted": inserted, "userIds": ids}))
}


async fn menu_get_row(conn: &mut sqlx::PgConnection, mid: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, remark FROM sys_menu WHERE menu_id=CAST($1 AS bigint) LIMIT 1) t", &[util::opt(mid.to_string())]).await?;
    Ok(r.map(|x| json!({
        "menuId": x.get("menu_id"), "menuName": x.get("menu_name"), "parentId": x.get("parent_id"),
        "orderNum": x.get("order_num"), "path": x.get("path"), "component": x.get("component"),
        "query": x.get("query_param"), "isFrame": x.get("is_frame"), "isCache": x.get("is_cache"),
        "menuType": x.get("menu_type"), "visible": x.get("visible"), "status": x.get("status"),
        "perms": x.get("perms"), "icon": x.get("icon"), "remark": x.get("remark")
    })))
}

async fn menu_treeselect(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let menus = menu_tree(all_menus(conn, auth).await?);
    Ok(json!({"menus": menus, "checkedKeys": []}))
}

async fn menu_role_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str) -> Result<Value, ApiError> {
    let id: i64 = rid.parse().map_err(|_| not_found())?;
    if role_row(conn, &auth.tenant_id, id).await?.is_null() { return Err(not_found()); }
    let menus = menu_tree(all_menus(conn, auth).await?);
    let checked: Vec<Value> = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id FROM sys_role_menu WHERE role_id=CAST($1 AS bigint) ORDER BY menu_id) t", &[util::opt(id.to_string())]).await?.iter().map(|x| json!(x.get("menu_id").and_then(as_i64).unwrap_or(0))).collect();
    Ok(json!({"menus": menus, "checkedKeys": checked}))
}

fn parse_lenient_ids(s: &str) -> Vec<i64> {
    let mut out = Vec::new(); let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() { cur.push(ch); }
        else if !cur.is_empty() { if let Ok(v) = cur.parse::<i64>() { out.push(v); } cur.clear(); }
    }
    if !cur.is_empty() { if let Ok(v) = cur.parse::<i64>() { out.push(v); } }
    out.sort_unstable(); out.dedup(); out
}

async fn menu_package_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext, pid: &str) -> Result<Value, ApiError> {
    let id: i64 = pid.parse().map_err(|_| not_found())?;
    let p = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT package_id, menu_ids FROM sys_tenant_package WHERE package_id=CAST($1 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(id.to_string())]).await?;
    let Some(p) = p else { return Err(not_found()); };
    let ids_s = p.get("menu_ids").and_then(Value::as_str).unwrap_or("");
    let checked: Vec<Value> = parse_lenient_ids(ids_s).into_iter().map(|x| json!(x)).collect();
    let menus = menu_tree(all_menus(conn, auth).await?);
    Ok(json!({"menus": menus, "checkedKeys": checked, "packageId": id}))
}

async fn menu_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = qp(query, "menuName"); let status = qp(query, "status");
    let mut w = "WHERE 1=1".to_string();
    if !kw.is_empty() { w.push_str(&format!(" AND menu_name ILIKE '%{}%'", kw.replace('\'', "''"))); }
    if !status.is_empty() { w.push_str(&format!(" AND status='{}'", status.replace('\'', "''"))); }
    let _ = auth;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, remark FROM sys_menu {} ORDER BY parent_id NULLS LAST, order_num NULLS LAST, menu_id) t", w), &[]).await?;
    let out: Vec<Value> = list.into_iter().map(|x| json!({
        "menuId": x.get("menu_id"), "menuName": x.get("menu_name"), "parentId": x.get("parent_id"),
        "orderNum": x.get("order_num"), "path": x.get("path"), "component": x.get("component"),
        "query": x.get("query_param"), "isFrame": x.get("is_frame"), "isCache": x.get("is_cache"),
        "menuType": x.get("menu_type"), "visible": x.get("visible"), "status": x.get("status"),
        "perms": x.get("perms"), "icon": x.get("icon"), "remark": x.get("remark")
    })).collect();
    Ok(Value::Array(out))
}

fn route_name(path: &str, menu_id: i64) -> String {
    let seg = path.trim_matches('/').rsplit('/').next().unwrap_or("").trim_matches(':');
    let cleaned: String = seg.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if cleaned.is_empty() { format!("Menu{}", menu_id) }
    else {
        let mut chars = cleaned.chars();
        let first = chars.next().unwrap().to_ascii_uppercase().to_string();
        format!("{}{}", first, chars.as_str())
    }
}

fn router_node(m: &Value, top: bool) -> Value {
    let menu_id = m.get("menuId").and_then(as_i64).unwrap_or(0);
    let mtype = m.get("menuType").and_then(Value::as_str).unwrap_or("C");
    let parent = m.get("parentId").and_then(as_i64).unwrap_or(0);
    let path = m.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    let component_raw = m.get("component").and_then(Value::as_str).unwrap_or("");
    let component = if mtype == "M" {
        if parent == 0 { "Layout".to_string() } else { "ParentView".to_string() }
    } else if component_raw.is_empty() {
        if parent == 0 { "Layout".to_string() } else { "ParentView".to_string() }
    } else { component_raw.to_string() };
    let hidden = m.get("visible").and_then(Value::as_str).unwrap_or("0") == "1";
    let no_cache = m.get("isCache").and_then(as_i64).unwrap_or(0) == 1;
    let mut node = json!({
        "name": route_name(&path, menu_id),
        "path": if top && path.is_empty() { "/".to_string() } else { path.clone() },
        "hidden": hidden,
        "component": component,
        "meta": {
            "title": m.get("menuName").cloned().unwrap_or(json!("")),
            "icon": m.get("icon").cloned().unwrap_or(json!("")),
            "noCache": no_cache,
            "link": if m.get("isFrame").and_then(as_i64).unwrap_or(1) == 0 { m.get("path").cloned().unwrap_or(json!(null)) } else { json!(null) }
        },
        "children": []
    });
    if let Some(q) = m.get("query").and_then(Value::as_str) {
        if !q.is_empty() { node["query"] = json!(q); }
    }
    if mtype == "M" { node["alwaysShow"] = json!(true); node["redirect"] = json!("noRedirect"); }
    node
}

async fn menu_routers(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let menus_all = all_menus(conn, auth).await?;
    let mut allowed: Vec<(i64, i64)> = Vec::new();
    if !auth.is_admin {
        let allowed_rows = rows(conn,
            "SELECT row_to_json(t)::text FROM (SELECT DISTINCT rm.menu_id FROM sys_role_menu rm JOIN sys_user_role ur ON ur.role_id=rm.role_id JOIN sys_role r ON r.role_id=rm.role_id WHERE ur.user_id=CAST($1 AS bigint) AND r.tenant_id=$2 AND COALESCE(r.del_flag,'0')='0' AND r.status='0') t",
            &[util::opt(auth.user_id.to_string()), util::opt(&auth.tenant_id)]).await?;
        for r in allowed_rows { if let Some(mid) = r.get("menu_id").and_then(as_i64) { allowed.push((mid, 0)); } }
    }
    let allowed_ids: HashSet<i64> = allowed.iter().map(|(id, _)| *id).collect();
    let mut items: Vec<Value> = Vec::new();
    for m in menus_all {
        let mid = m.get("menuId").and_then(as_i64).unwrap_or(0);
        let mtype = m.get("menuType").and_then(Value::as_str).unwrap_or("");
        if mtype != "M" && mtype != "C" { continue; }
        if m.get("status").and_then(Value::as_str).unwrap_or("0") != "0" { continue; }
        if !auth.is_admin && !allowed_ids.contains(&mid) { continue; }
        if m.get("visible").and_then(Value::as_str).unwrap_or("0") == "1" { continue; }
        items.push(m);
    }
    // 去掉父节点不可见/无权限的孤儿节点：重复裁剪直到稳定
    loop {
        let ids: HashSet<i64> = items.iter().filter_map(|m| m.get("menuId").and_then(as_i64)).collect();
        let before = items.len();
        let top_dirs: HashSet<i64> = items.iter().filter(|m| m.get("parentId").and_then(as_i64).unwrap_or(0) == 0).filter_map(|m| m.get("menuId").and_then(as_i64)).collect();
        items.retain(|m| {
            let pid = m.get("parentId").and_then(as_i64).unwrap_or(0);
            pid == 0 || (ids.contains(&pid) && (top_dirs.contains(&pid) || top_dirs.is_empty() || true))
        });
        if items.len() == before { break; }
    }
    // 只保留从根节点可达的节点
    let mut reachable: HashSet<i64> = top_dirs_of(&items);
    loop {
        let mut changed = false;
        for m in &items {
            let mid = m.get("menuId").and_then(as_i64).unwrap_or(0);
            let pid = m.get("parentId").and_then(as_i64).unwrap_or(0);
            if reachable.contains(&pid) && !reachable.contains(&mid) { reachable.insert(mid); changed = true; }
        }
        if !changed { break; }
    }
    items.retain(|m| {
        let mid = m.get("menuId").and_then(as_i64).unwrap_or(0);
        let pid = m.get("parentId").and_then(as_i64).unwrap_or(0);
        reachable.contains(&mid) || (pid == 0 && reachable.contains(&mid))
    });
    let mut by_parent: HashMap<i64, Vec<Value>> = HashMap::new();
    for m in &items {
        let pid = m.get("parentId").and_then(as_i64).unwrap_or(0);
        by_parent.entry(pid).or_default().push(m.clone());
    }
    fn build_router(pid: i64, by_parent: &HashMap<i64, Vec<Value>>) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(list) = by_parent.get(&pid) {
            for m in list {
                let mid = m.get("menuId").and_then(as_i64).unwrap_or(0);
                let mut node = router_node(m, pid == 0);
                let kids = build_router(mid, by_parent);
                node["children"] = json!(kids);
                out.push(node);
            }
        }
        out
    }
    Ok(Value::Array(build_router(0, &by_parent)))
}

fn top_dirs_of(items: &[Value]) -> HashSet<i64> {
    items.iter().filter(|m| m.get("parentId").and_then(as_i64).unwrap_or(0) == 0).filter_map(|m| m.get("menuId").and_then(as_i64)).collect()
}


fn b_flag(body: &Value, keys: &[&str], default: &str) -> String {
    for k in keys {
        match body.get(*k) {
            Some(Value::Bool(b)) => return if *b { "1".to_string() } else { "0".to_string() },
            Some(Value::Number(n)) => return n.as_i64().unwrap_or(0).to_string(),
            Some(Value::String(s)) => if s.trim() == "true" { return "1".to_string(); } else if s.trim() == "false" { return "0".to_string(); } else if !s.trim().is_empty() { return s.trim().to_string(); },
            _ => {}
        }
    }
    default.to_string()
}

async fn menu_get(conn: &mut sqlx::PgConnection, mid: &str) -> Result<Value, ApiError> {
    let id: i64 = mid.parse().map_err(|_| not_found())?;
    match menu_get_row(conn, id).await? {
        Some(v) => Ok(v),
        None => Err(not_found()),
    }
}

fn validate_menu_type(mt: &str) -> Result<(), ApiError> {
    if !["M", "C", "F"].contains(&mt) { return Err(bad("menuType 仅支持 M 目录 / C 菜单 / F 按钮")); }
    Ok(())
}

async fn menu_parent_ok(conn: &mut sqlx::PgConnection, parent_id: i64, menu_id: Option<i64>) -> Result<(), ApiError> {
    if parent_id == 0 { return Ok(()); }
    if let Some(mid) = menu_id { if parent_id == mid { return Err(bad("上级菜单不能选择自己")); } }
    let Some(p) = menu_get_row(conn, parent_id).await? else { return Err(bad("上级菜单不存在")); };
    if p.get("menuType").and_then(Value::as_str) == Some("F") { return Err(bad("按钮类型不能作为上级菜单")); }
    if let Some(mid) = menu_id {
        // 沿父链向上校验，防止把菜单挂到自己的后代下形成环
        let mut cur = parent_id; let mut guard = 0;
        while cur != 0 && guard < 200 {
            if cur == mid { return Err(bad("上级菜单不能选择自己的子菜单")); }
            cur = util::one(conn, "SELECT to_json(parent_id)::text FROM sys_menu WHERE menu_id=CAST($1 AS bigint) LIMIT 1", &[util::opt(cur.to_string())]).await?.and_then(|v| as_i64(&v)).unwrap_or(0);
            guard += 1;
        }
    }
    Ok(())
}

async fn menu_name_unique(conn: &mut sqlx::PgConnection, name: &str, parent_id: i64, exclude: i64) -> Result<bool, ApiError> {
    let n = count(conn, &format!("SELECT COUNT(*) FROM sys_menu WHERE menu_name='{}' AND COALESCE(parent_id,0)={parent_id} AND menu_id<>{exclude}", name.replace('\'', "''")), &[]).await;
    Ok(n == 0)
}

async fn menu_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["menuName", "menu_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("menuName 不能为空")); }
    if name.chars().count() > 50 { return Err(bad("menuName 不能超过 50 个字符")); }
    let parent_id = b_i64(body, &["parentId", "parent_id"]).unwrap_or(0);
    let mtype = b_str(body, &["menuType", "menu_type"]).map(|x| x.trim().to_uppercase()).unwrap_or_else(|| "C".to_string());
    validate_menu_type(&mtype)?;
    menu_parent_ok(conn, parent_id, None).await?;
    if !menu_name_unique(conn, &name, parent_id, 0).await? { return Err(bad("同级下菜单名称已存在")); }
    let path = b_str(body, &["path"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if (mtype == "M" || mtype == "C") && path.is_empty() { return Err(bad("目录和菜单类型 path 不能为空")); }
    let component = b_str(body, &["component"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let query = b_str(body, &["query", "queryParam", "query_param"]).unwrap_or_default();
    let order = b_i64(body, &["orderNum", "order_num"]).unwrap_or(0) as i32;
    let is_frame = b_flag(body, &["isFrame", "is_frame"], "1");
    if is_frame != "0" && is_frame != "1" { return Err(bad("isFrame 仅支持 0/1")); }
    let is_cache = b_flag(body, &["isCache", "is_cache"], "0");
    if is_cache != "0" && is_cache != "1" { return Err(bad("isCache 仅支持 0/1")); }
    let visible = b_flag(body, &["visible"], "0");
    if visible != "0" && visible != "1" { return Err(bad("visible 仅支持 0 显示 / 1 隐藏")); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("status 仅支持 0 正常 / 1 停用")); }
    let perms = b_str(body, &["perms"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if perms.len() > 100 { return Err(bad("perms 不能超过 100 个字符")); }
    let icon = b_str(body, &["icon"]).unwrap_or_else(|| "#".to_string());
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let mid: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(menu_id),0)+1 FROM sys_menu").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_menu(menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,now(),$15,now(),$16)")
        .bind(mid).bind(&name).bind(parent_id).bind(order).bind(&path).bind(&component).bind(&query).bind(is_frame.parse::<i32>().unwrap_or(1)).bind(is_cache.parse::<i32>().unwrap_or(0)).bind(&mtype).bind(&visible).bind(&status).bind(&perms).bind(&icon).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"menuId": mid}))
}

async fn menu_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let mid = b_i64(body, &["menuId", "menu_id"]).ok_or_else(|| bad("menuId 不能为空"))?;
    let Some(cur) = menu_get_row(conn, mid).await? else { return Err(not_found()); };
    let name = b_str(body, &["menuName", "menu_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(n) = &name { if n.chars().count() > 50 { return Err(bad("menuName 不能超过 50 个字符")); } }
    let parent_id = b_i64(body, &["parentId", "parent_id"]);
    let eff_parent = parent_id.unwrap_or_else(|| cur.get("parentId").and_then(as_i64).unwrap_or(0));
    if let Some(pid) = parent_id { menu_parent_ok(conn, pid, Some(mid)).await?; }
    let eff_name = name.clone().unwrap_or_else(|| cur.get("menuName").and_then(Value::as_str).unwrap_or("").to_string());
    if !menu_name_unique(conn, &eff_name, eff_parent, mid).await? { return Err(bad("同级下菜单名称已存在")); }
    let mtype = b_str(body, &["menuType", "menu_type"]).map(|x| x.trim().to_uppercase()).or_else(|| cur.get("menuType").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| "C".to_string());
    validate_menu_type(&mtype)?;
    let path = b_str(body, &["path"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).or_else(|| cur.get("path").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
    if (mtype == "M" || mtype == "C") && path.is_empty() { return Err(bad("目录和菜单类型 path 不能为空")); }
    let component = b_str(body, &["component"]).map(|x| x.trim().to_string());
    let query = b_str(body, &["query", "queryParam", "query_param"]);
    let order = b_i64(body, &["orderNum", "order_num"]).map(|x| x as i32);
    let is_frame = if body.get("isFrame").is_some() || body.get("is_frame").is_some() { Some(b_flag(body, &["isFrame", "is_frame"], "1")) } else { None };
    if let Some(f) = &is_frame { if f != "0" && f != "1" { return Err(bad("isFrame 仅支持 0/1")); } }
    let is_cache = if body.get("isCache").is_some() || body.get("is_cache").is_some() { Some(b_flag(body, &["isCache", "is_cache"], "0")) } else { None };
    if let Some(f) = &is_cache { if f != "0" && f != "1" { return Err(bad("isCache 仅支持 0/1")); } }
    let visible = if body.get("visible").is_some() { Some(b_flag(body, &["visible"], "0")) } else { None };
    if let Some(v) = &visible { if v != "0" && v != "1" { return Err(bad("visible 仅支持 0 显示 / 1 隐藏")); } }
    let status = if body.get("status").is_some() { Some(b_flag(body, &["status"], "0")) } else { None };
    if let Some(v) = &status { if v != "0" && v != "1" { return Err(bad("status 仅支持 0 正常 / 1 停用")); } }
    let perms = b_str(body, &["perms"]).map(|x| x.trim().to_string());
    if let Some(p) = &perms { if p.len() > 100 { return Err(bad("perms 不能超过 100 个字符")); } }
    let icon = b_str(body, &["icon"]);
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_menu SET menu_name=COALESCE($1,menu_name), parent_id=COALESCE($2,parent_id), order_num=COALESCE($3,order_num), path=COALESCE($4,path), component=COALESCE($5,component), query_param=COALESCE($6,query_param), is_frame=COALESCE($7,is_frame), is_cache=COALESCE($8,is_cache), menu_type=COALESCE($9,menu_type), visible=COALESCE($10,visible), status=COALESCE($11,status), perms=COALESCE($12,perms), icon=COALESCE($13,icon), remark=COALESCE($14,remark), update_by=$15, update_time=now() WHERE menu_id=$16")
        .bind(&name).bind(parent_id).bind(order).bind(if path.is_empty() { None::<String> } else { Some(path) }).bind(&component).bind(&query).bind(is_frame.and_then(|x| x.parse::<i32>().ok())).bind(is_cache.and_then(|x| x.parse::<i32>().ok())).bind(&mtype).bind(&visible).bind(&status).bind(&perms).bind(&icon).bind(&remark).bind(auth.user_id).bind(mid)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn menu_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let _ = auth;
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("菜单ID无效")); }
    for mid in &list {
        if menu_get_row(conn, *mid).await?.is_none() { continue; }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_menu WHERE COALESCE(parent_id,0)={mid}"), &[]).await > 0 { return Err(bad(&format!("存在子菜单不允许删除: {mid}"))); }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_role_menu WHERE menu_id={mid}"), &[]).await > 0 { return Err(bad(&format!("菜单已分配给角色不允许删除: {mid}"))); }
    }
    let mut deleted = 0i64;
    for mid in &list {
        let n = sqlx::query("DELETE FROM sys_menu WHERE menu_id=$1").bind(*mid).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

async fn menu_cascade_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("菜单ID无效")); }
    let mut all: Vec<(i64,)> = Vec::new();
    for mid in &list {
        if menu_get_row(conn, *mid).await?.is_none() { return Err(bad(&format!("菜单不存在: {mid}"))); }
    }
    let in_clause = list.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    let rows_v = rows(conn, &format!("WITH RECURSIVE t AS (SELECT menu_id FROM sys_menu WHERE menu_id IN ({in_clause}) UNION SELECT m.menu_id FROM sys_menu m JOIN t ON m.parent_id=t.menu_id) SELECT to_json(menu_id)::text FROM t ORDER BY menu_id"), &[]).await?;
    for r in rows_v { if let Some(v) = as_i64(&r) { all.push((v,)); } }
    let all_ids: Vec<i64> = all.into_iter().map(|(x,)| x).collect();
    if all_ids.is_empty() { return Err(not_found()); }
    let del_clause = all_ids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM sys_role_menu WHERE menu_id IN ({del_clause})"))).execute(&mut *conn).await.map_err(ApiError::from)?;
    let n = sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM sys_menu WHERE menu_id IN ({del_clause})"))).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
    let _ = auth;
    Ok(json!({"deleted": n, "menuIds": all_ids, "roleMenuCleared": true}))
}


fn dept_json(x: &Value) -> Value {
    json!({
        "deptId": x.get("dept_id"), "tenantId": x.get("tenant_id"), "parentId": x.get("parent_id"),
        "ancestors": x.get("ancestors"), "deptName": x.get("dept_name"), "deptCategory": x.get("dept_category"),
        "orderNum": x.get("order_num"), "leader": x.get("leader"), "phone": x.get("phone"),
        "email": x.get("email"), "status": x.get("status"), "deptCode": x.get("dept_code"),
        "deptType": x.get("dept_type"), "createTime": x.get("create_time")
    })
}

async fn dept_row(conn: &mut sqlx::PgConnection, tenant: &str, did: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, tenant_id, parent_id, ancestors, dept_name, dept_category, order_num, leader, phone, email, status, dept_code, dept_type, create_time FROM sys_dept WHERE tenant_id=$1 AND dept_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(tenant), util::opt(did.to_string())]).await?;
    Ok(r.map(|x| dept_json(&x)))
}

async fn dept_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = qp(query, "deptName"); let status = qp(query, "status");
    let mut w = format!("WHERE tenant_id='{}' AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"));
    if !kw.is_empty() { w.push_str(&format!(" AND dept_name ILIKE '%{}%'", kw.replace('\'', "''"))); }
    if !status.is_empty() { w.push_str(&format!(" AND status='{}'", status.replace('\'', "''"))); }
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT dept_id, tenant_id, parent_id, ancestors, dept_name, dept_category, order_num, leader, phone, email, status, dept_code, dept_type, create_time FROM sys_dept {} ORDER BY parent_id NULLS LAST, order_num NULLS LAST, dept_id) t", w), &[]).await?;
    Ok(Value::Array(list.iter().map(dept_json).collect()))
}

async fn dept_optionselect(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, parent_id, dept_name, order_num, status, leader, phone, email FROM sys_dept WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY parent_id NULLS LAST, order_num NULLS LAST, dept_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let out: Vec<Value> = list.into_iter().map(|x| json!({"deptId": x.get("dept_id"), "parentId": x.get("parent_id"), "deptName": x.get("dept_name"), "orderNum": x.get("order_num"), "status": x.get("status"), "leader": x.get("leader"), "phone": x.get("phone"), "email": x.get("email")})).collect();
    Ok(Value::Array(out))
}

async fn dept_parent_options(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = dept_optionselect(conn, auth).await?;
    Ok(json!({"items": list, "total": list.as_array().map(|a| a.len()).unwrap_or(0)}))
}

async fn dept_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, did: &str) -> Result<Value, ApiError> {
    let id: i64 = did.parse().map_err(|_| not_found())?;
    let Some(mut d) = dept_row(conn, &auth.tenant_id, id).await? else { return Err(not_found()); };
    let pid = d.get("parentId").and_then(as_i64).unwrap_or(0);
    let pname = if pid > 0 { dept_row(conn, &auth.tenant_id, pid).await?.and_then(|p| p.get("deptName").cloned()) } else { None };
    d["parentName"] = pname.unwrap_or(Value::Null);
    Ok(d)
}

async fn dept_validate(conn: &mut sqlx::PgConnection, auth: &AuthContext, name: &str, parent_id: i64, code: &str, exclude: i64) -> Result<(), ApiError> {
    if name.is_empty() { return Err(bad("deptName 不能为空")); }
    if name.chars().count() > 50 { return Err(bad("deptName 不能超过 50 个字符")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    if count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE tenant_id='{tenant}' AND dept_name='{}' AND COALESCE(parent_id,0)={parent_id} AND COALESCE(del_flag,'0')='0' AND dept_id<>{exclude}", name.replace('\'', "''")), &[]).await > 0 {
        return Err(bad("同级下部门名称已存在"));
    }
    if !code.is_empty() {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE tenant_id='{tenant}' AND dept_code='{}' AND COALESCE(del_flag,'0')='0' AND dept_id<>{exclude}", code.replace('\'', "''")), &[]).await > 0 {
            return Err(bad("部门编码已存在"));
        }
    }
    Ok(())
}

async fn dept_ancestors_for(conn: &mut sqlx::PgConnection, auth: &AuthContext, parent_id: i64, exclude: i64) -> Result<String, ApiError> {
    if parent_id == 0 { return Ok("0".to_string()); }
    if parent_id == exclude { return Err(bad("上级部门不能选择自己")); }
    let Some(p) = dept_row(conn, &auth.tenant_id, parent_id).await? else { return Err(bad("上级部门不存在")); };
    if exclude > 0 {
        let mut cur = parent_id; let mut guard = 0;
        while cur != 0 && guard < 200 {
            if cur == exclude { return Err(bad("上级部门不能选择自己的下级部门")); }
            cur = dept_row(conn, &auth.tenant_id, cur).await?.and_then(|x| x.get("parentId").and_then(as_i64)).unwrap_or(0);
            guard += 1;
        }
    }
    let pa = p.get("ancestors").and_then(Value::as_str).unwrap_or("0").trim_matches(',').to_string();
    if pa.is_empty() { Ok(format!("0,{}", parent_id)) } else { Ok(format!("{},{}", pa, parent_id)) }
}

async fn dept_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["deptName", "dept_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let parent_id = b_i64(body, &["parentId", "parent_id"]).unwrap_or(0);
    let code = b_str(body, &["deptCode", "dept_code"]).map(|x| x.trim().to_string()).unwrap_or_default();
    dept_validate(conn, auth, &name, parent_id, &code, 0).await?;
    let ancestors = dept_ancestors_for(conn, auth, parent_id, 0).await?;
    let email = b_str(body, &["email"]).unwrap_or_default();
    if !email.is_empty() && !email.contains('@') { return Err(bad("邮箱格式不正确")); }
    let order_num = b_i64(body, &["orderNum", "order_num"]).unwrap_or(0) as i32;
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("部门状态仅支持 0 正常 / 1 停用")); }
    let leader = b_i64(body, &["leader"]);
    let phone = b_str(body, &["phone"]).unwrap_or_default();
    let category = b_str(body, &["deptCategory", "dept_category"]);
    let dtype = b_str(body, &["deptType", "dept_type"]);
    let did: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(dept_id),0)+1 FROM sys_dept").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_dept(dept_id, tenant_id, parent_id, ancestors, dept_name, dept_category, order_num, leader, phone, email, status, del_flag, create_by, create_time, update_by, update_time, dept_code, dept_type) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'0',$12,now(),$12,now(),$13,$14)")
        .bind(did).bind(&auth.tenant_id).bind(parent_id).bind(&ancestors).bind(&name).bind(&category).bind(order_num).bind(&leader).bind(&phone).bind(&email).bind(&status).bind(auth.user_id).bind(&code).bind(&dtype)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"deptId": did, "ancestors": ancestors}))
}

async fn dept_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let did = b_i64(body, &["deptId", "dept_id"]).ok_or_else(|| bad("deptId 不能为空"))?;
    let Some(cur) = dept_row(conn, &auth.tenant_id, did).await? else { return Err(not_found()); };
    let name = b_str(body, &["deptName", "dept_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| cur.get("deptName").and_then(Value::as_str).unwrap_or("").to_string());
    let parent_id = b_i64(body, &["parentId", "parent_id"]).unwrap_or_else(|| cur.get("parentId").and_then(as_i64).unwrap_or(0));
    let code = b_str(body, &["deptCode", "dept_code"]).map(|x| x.trim().to_string()).unwrap_or_else(|| cur.get("deptCode").and_then(Value::as_str).unwrap_or("").to_string());
    dept_validate(conn, auth, &name, parent_id, &code, did).await?;
    let old_anc = cur.get("ancestors").and_then(Value::as_str).unwrap_or("0").to_string();
    let new_anc = dept_ancestors_for(conn, auth, parent_id, did).await?;
    let email = b_str(body, &["email"]);
    if let Some(e) = &email { if !e.is_empty() && !e.contains('@') { return Err(bad("邮箱格式不正确")); } }
    let order = b_i64(body, &["orderNum", "order_num"]).map(|x| x as i32);
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("部门状态仅支持 0 正常 / 1 停用")); } Some(s) } else { None };
    let leader = b_i64(body, &["leader"]); let phone = b_str(body, &["phone"]);
    let category = b_str(body, &["deptCategory", "dept_category"]); let dtype = b_str(body, &["deptType", "dept_type"]);
    sqlx::query("UPDATE sys_dept SET dept_name=$1, parent_id=$2, ancestors=$3, dept_category=COALESCE($4,dept_category), order_num=COALESCE($5,order_num), leader=COALESCE($6,leader), phone=COALESCE($7,phone), email=COALESCE($8,email), status=COALESCE($9,status), dept_code=$10, dept_type=COALESCE($11,dept_type), update_by=$12, update_time=now() WHERE tenant_id=$13 AND dept_id=$14")
        .bind(&name).bind(parent_id).bind(&new_anc).bind(&category).bind(order).bind(&leader).bind(&phone).bind(&email).bind(&status).bind(&code).bind(&dtype).bind(auth.user_id).bind(&auth.tenant_id).bind(did)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    if new_anc != old_anc {
        // 同步全部子孙部门 ancestors 前缀
        let old_prefix = format!("{},{}", old_anc, did);
        let new_prefix = format!("{},{}", new_anc, did);
        let kids = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, ancestors FROM sys_dept WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND dept_id<>CAST($2 AS bigint) AND (ancestors=$3 OR ancestors LIKE $4)) t", &[util::opt(&auth.tenant_id), util::opt(did.to_string()), util::opt(&old_prefix), util::opt(&format!("{}%", old_prefix))]).await?;
        for k in kids {
            let ka = k.get("ancestors").and_then(Value::as_str).unwrap_or("").to_string();
            let na = ka.replacen(&old_prefix, &new_prefix, 1);
            if let Some(kid) = k.get("dept_id").and_then(as_i64) {
                sqlx::query("UPDATE sys_dept SET ancestors=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND dept_id=$4").bind(&na).bind(auth.user_id).bind(&auth.tenant_id).bind(kid).execute(&mut *conn).await.map_err(ApiError::from)?;
            }
        }
    }
    Ok(Value::Null)
}

async fn dept_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("部门ID无效")); }
    for did in &list {
        let Some(_) = dept_row(conn, &auth.tenant_id, *did).await? else { continue; };
        if count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE tenant_id='{}' AND COALESCE(parent_id,0)={did} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''")), &[]).await > 0 {
            return Err(bad(&format!("存在下级部门不允许删除: {did}")));
        }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{}' AND dept_id={did} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''")), &[]).await > 0 {
            return Err(bad(&format!("部门存在用户不允许删除: {did}")));
        }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_role_dept WHERE dept_id={did}"), &[]).await > 0 {
            return Err(bad(&format!("部门已分配给角色不允许删除: {did}")));
        }
    }
    let mut deleted = 0i64;
    for did in &list {
        let n = sqlx::query("UPDATE sys_dept SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE tenant_id=$2 AND dept_id=$3 AND COALESCE(del_flag,'0')='0'")
            .bind(auth.user_id).bind(&auth.tenant_id).bind(*did).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

async fn dept_move_impact(conn: &mut sqlx::PgConnection, auth: &AuthContext, did: &str) -> Result<Value, ApiError> {
    let id: i64 = did.parse().map_err(|_| not_found())?;
    let Some(d) = dept_row(conn, &auth.tenant_id, id).await? else { return Err(not_found()); };
    let prefix = format!("{},{}", d.get("ancestors").and_then(Value::as_str).unwrap_or("0").trim_matches(','), id);
    let exact = format!("{},{}", d.get("ancestors").and_then(Value::as_str).unwrap_or("0").trim_matches(','), id);
    let mut w = format!("tenant_id='{}' AND COALESCE(del_flag,'0')='0' AND dept_id<>{id} AND (ancestors='{exact}' OR ancestors LIKE '{prefix},%')", auth.tenant_id.replace('\'', "''"));
    let descendants = count(conn, &format!("SELECT COUNT(*) FROM sys_dept WHERE {}", w), &[]).await;
    let users = count(conn, &format!("SELECT COUNT(*) FROM sys_user u WHERE u.tenant_id='{}' AND COALESCE(u.del_flag,'0')='0' AND (u.dept_id={id} OR EXISTS (SELECT 1 FROM sys_dept x WHERE x.tenant_id=u.tenant_id AND x.dept_id=u.dept_id AND (x.dept_id={id} OR x.ancestors='{exact}' OR x.ancestors LIKE '{prefix},%')))", auth.tenant_id.replace('\'', "''")), &[]).await;
    let roles = count(conn, &format!("SELECT COUNT(*) FROM sys_role_dept rd JOIN sys_dept x ON x.dept_id=rd.dept_id WHERE x.tenant_id='{}' AND COALESCE(x.del_flag,'0')='0' AND (x.dept_id={id} OR x.ancestors='{exact}' OR x.ancestors LIKE '{prefix},%')", auth.tenant_id.replace('\'', "''")), &[]).await;
    let _ = &mut w;
    Ok(json!({"deptId": id, "descendantCount": descendants, "userCount": users, "roleCount": roles, "canMove": true, "childrenCount": descendants}))
}


fn post_json(x: &Value) -> Value {
    json!({
        "postId": x.get("post_id"), "tenantId": x.get("tenant_id"), "deptId": x.get("dept_id"),
        "deptName": x.get("dept_name"), "postCode": x.get("post_code"), "postCategory": x.get("post_category"),
        "postName": x.get("post_name"), "postSort": x.get("post_sort"), "status": x.get("status"),
        "createTime": x.get("create_time"), "remark": x.get("remark")
    })
}

async fn post_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, pid: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT p.post_id, p.tenant_id, p.dept_id, d.dept_name, p.post_code, p.post_category, p.post_name, p.post_sort, p.status, p.create_time, p.remark FROM sys_post p LEFT JOIN sys_dept d ON d.tenant_id=p.tenant_id AND d.dept_id=p.dept_id WHERE p.tenant_id=$1 AND p.post_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(pid.to_string())]).await?;
    Ok(r.map(|x| post_json(&x)))
}

async fn post_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, pid: &str) -> Result<Value, ApiError> {
    let id: i64 = pid.parse().map_err(|_| not_found())?;
    match post_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn post_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let mut w = format!("WHERE p.tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("postCode", "p.post_code"), ("postName", "p.post_name"), ("postCategory", "p.post_category"), ("status", "p.status")] {
        let v = qp(query, k); if v.is_empty() { continue; }
        let e = v.replace('\'', "''");
        if k == "status" { w.push_str(&format!(" AND {col}='{e}'")); } else { w.push_str(&format!(" AND {col} ILIKE '%{e}%'")); }
    }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_post p {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT p.post_id, p.tenant_id, p.dept_id, d.dept_name, p.post_code, p.post_category, p.post_name, p.post_sort, p.status, p.create_time, p.remark FROM sys_post p LEFT JOIN sys_dept d ON d.tenant_id=p.tenant_id AND d.dept_id=p.dept_id {} ORDER BY p.post_sort NULLS LAST, p.post_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.iter().map(post_json).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn post_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let v = post_list(conn, auth, &format!("{}&pageSize=500&pageNum=1", kept.join("&"))).await?;
    let items = v.get("items").cloned().unwrap_or(json!([])); let total = items.as_array().map(|a| a.len()).unwrap_or(0);
    Ok(json!({"fileName": "post_export.json", "contentType": "application/json", "total": total, "rows": items, "columns": ["postId","postCode","postName","postSort","deptId","deptName","status","createTime"]}))
}

async fn post_dept_tree(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    Ok(json!({"depts": dept_tree(conn, auth).await?}))
}

async fn post_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["postName", "post_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let code = b_str(body, &["postCode", "post_code"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("postName 不能为空")); }
    if code.is_empty() { return Err(bad("postCode 不能为空")); }
    if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err(bad("postCode 仅允许字母、数字、下划线和横线")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    if count(conn, &format!("SELECT COUNT(*) FROM sys_post WHERE tenant_id='{tenant}' AND post_code='{}'", code.replace('\'', "''")), &[]).await > 0 { return Err(bad("岗位编码已存在")); }
    if count(conn, &format!("SELECT COUNT(*) FROM sys_post WHERE tenant_id='{tenant}' AND post_name='{}'", name.replace('\'', "''")), &[]).await > 0 { return Err(bad("岗位名称已存在")); }
    let dept_id = b_i64(body, &["deptId", "dept_id"]).unwrap_or(0);
    if dept_id > 0 && dept_row(conn, &auth.tenant_id, dept_id).await?.is_none() { return Err(bad("所属部门不存在")); }
    let sort = b_i64(body, &["postSort", "post_sort"]).unwrap_or(0) as i32;
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("岗位状态仅支持 0 正常 / 1 停用")); }
    let category = b_str(body, &["postCategory", "post_category"]);
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let pid: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(post_id),0)+1 FROM sys_post").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_post(post_id, tenant_id, dept_id, post_code, post_category, post_name, post_sort, status, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,now(),$9,now(),$10)")
        .bind(pid).bind(&auth.tenant_id).bind(dept_id).bind(&code).bind(&category).bind(&name).bind(sort).bind(&status).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"postId": pid}))
}

async fn post_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let pid = b_i64(body, &["postId", "post_id"]).ok_or_else(|| bad("postId 不能为空"))?;
    let Some(cur) = post_row(conn, auth, pid).await? else { return Err(not_found()); };
    let name = b_str(body, &["postName", "post_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let code = b_str(body, &["postCode", "post_code"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let tenant = auth.tenant_id.replace('\'', "''");
    if let Some(c) = &code {
        if !c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-') { return Err(bad("postCode 格式不正确")); }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_post WHERE tenant_id='{tenant}' AND post_code='{}' AND post_id<>{pid}", c.replace('\'', "''")), &[]).await > 0 { return Err(bad("岗位编码已存在")); }
    }
    if let Some(n) = &name {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_post WHERE tenant_id='{tenant}' AND post_name='{}' AND post_id<>{pid}", n.replace('\'', "''")), &[]).await > 0 { return Err(bad("岗位名称已存在")); }
    }
    let dept = b_i64(body, &["deptId", "dept_id"]);
    if let Some(d) = dept { if d > 0 && dept_row(conn, &auth.tenant_id, d).await?.is_none() { return Err(bad("所属部门不存在")); } }
    let sort = b_i64(body, &["postSort", "post_sort"]).map(|x| x as i32);
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("岗位状态仅支持 0 正常 / 1 停用")); } Some(s) } else { None };
    let category = b_str(body, &["postCategory", "post_category"]);
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_post SET post_name=COALESCE($1,post_name), post_code=COALESCE($2,post_code), dept_id=COALESCE($3,dept_id), post_sort=COALESCE($4,post_sort), status=COALESCE($5,status), post_category=COALESCE($6,post_category), remark=COALESCE($7,remark), update_by=$8, update_time=now() WHERE tenant_id=$9 AND post_id=$10")
        .bind(&name).bind(&code).bind(dept).bind(sort).bind(&status).bind(&category).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(pid)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    let _ = cur;
    Ok(Value::Null)
}

async fn post_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("岗位ID无效")); }
    for pid in &list {
        if count(conn, &format!("SELECT COUNT(*) FROM sys_user_post WHERE post_id={pid}"), &[]).await > 0 {
            return Err(bad(&format!("岗位已分配给用户不允许删除: {pid}")));
        }
    }
    let mut deleted = 0i64;
    for pid in &list {
        let n = sqlx::query("DELETE FROM sys_post WHERE tenant_id=$1 AND post_id=$2").bind(&auth.tenant_id).bind(*pid).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

fn area_json(x: &Value) -> Value {
    json!({
        "pkid": x.get("pkid"), "areaId": x.get("area_id"), "parentAreaId": x.get("parent_area_id"),
        "areaName": x.get("area_name"), "lat": x.get("lat"), "lng": x.get("lng"),
        "layered": x.get("layered"), "sort": x.get("sort"), "address": x.get("address"), "tenantId": x.get("tenant_id")
    })
}

async fn area_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, pkid: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area WHERE tenant_id=$1 AND pkid=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(pkid.to_string())]).await?;
    Ok(r.map(|x| area_json(&x)))
}

async fn area_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let mut w = format!("WHERE tenant_id='{}' AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"));
    let name = qp(query, "areaName"); if !name.is_empty() { w.push_str(&format!(" AND area_name ILIKE '%{}%'", name.replace('\'', "''"))); }
    let parent = qp(query, "parentAreaId"); if !parent.is_empty() { w.push_str(&format!(" AND parent_area_id={}", parent.parse::<i64>().unwrap_or(-1))); }
    let layered = qp(query, "layered"); if !layered.is_empty() { w.push_str(&format!(" AND layered={}", layered.parse::<i64>().unwrap_or(-1))); }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_dic_area {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area {} ORDER BY layered NULLS LAST, sort NULLS LAST, pkid LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(area_json).collect(), total, p, s))
}

async fn area_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = area_list_rows(conn, auth, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn area_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, total, _, _) = area_list_rows(conn, auth, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    let _ = total;
    Ok(json!({"fileName": "area_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["pkid","areaId","parentAreaId","areaName","layered","sort","address"]}))
}

async fn area_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, pid: &str) -> Result<Value, ApiError> {
    let id: i64 = pid.parse().map_err(|_| not_found())?;
    match area_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn area_children(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let parent: i64 = qp(query, "parentAreaId").parse().map_err(|_| bad("parentAreaId 不能为空"))?;
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area WHERE tenant_id=$1 AND parent_area_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort NULLS LAST, pkid) t", &[util::opt(&auth.tenant_id), util::opt(parent.to_string())]).await?;
    Ok(Value::Array(list.iter().map(area_json).collect()))
}

async fn area_next_level(conn: &mut sqlx::PgConnection, auth: &AuthContext, aid: &str) -> Result<Value, ApiError> {
    let parent: i64 = aid.parse().map_err(|_| bad("上级区域ID无效"))?;
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area WHERE tenant_id=$1 AND parent_area_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort NULLS LAST, pkid) t", &[util::opt(&auth.tenant_id), util::opt(parent.to_string())]).await?;
    Ok(Value::Array(list.iter().map(area_json).collect()))
}

async fn area_provinces(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND (parent_area_id=0 OR layered=1) ORDER BY sort NULLS LAST, pkid) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Value::Array(list.iter().map(area_json).collect()))
}

async fn area_subtree_pkids(conn: &mut sqlx::PgConnection, auth: &AuthContext, area_id: i64) -> Result<Vec<i64>, ApiError> {
    let list = rows(conn, "WITH RECURSIVE t AS (SELECT pkid, area_id FROM sys_dic_area WHERE tenant_id=$1 AND area_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' UNION SELECT c.pkid, c.area_id FROM sys_dic_area c JOIN t ON c.parent_area_id=t.area_id WHERE c.tenant_id=$1 AND COALESCE(c.del_flag,'0')='0') SELECT to_json(pkid)::text FROM t ORDER BY pkid", &[util::opt(&auth.tenant_id), util::opt(area_id.to_string())]).await?;
    Ok(list.iter().filter_map(as_i64).collect())
}

async fn area_subtree_ids(conn: &mut sqlx::PgConnection, auth: &AuthContext, aid: &str) -> Result<Value, ApiError> {
    let id: i64 = aid.parse().map_err(|_| bad("区域ID无效"))?;
    let pkids = area_subtree_pkids(conn, auth, id).await?;
    if pkids.is_empty() { return Ok(json!([])); }
    let list = rows(conn, &format!("SELECT to_json(area_id)::text FROM sys_dic_area WHERE tenant_id='{}' AND pkid IN ({}) ORDER BY layered NULLS LAST, pkid", auth.tenant_id.replace('\'', "''"), pkids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")), &[]).await?;
    let ids: Vec<i64> = list.iter().filter_map(as_i64).collect();
    Ok(json!(ids))
}

async fn area_exclude(conn: &mut sqlx::PgConnection, auth: &AuthContext, aid: &str) -> Result<Value, ApiError> {
    let id: i64 = aid.parse().map_err(|_| bad("区域ID无效"))?;
    let pkids = area_subtree_pkids(conn, auth, id).await?;
    let excl = if pkids.is_empty() { "0".to_string() } else { pkids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",") };
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id FROM sys_dic_area WHERE tenant_id='{}' AND COALESCE(del_flag,'0')='0' AND pkid NOT IN ({}) ORDER BY layered NULLS LAST, sort NULLS LAST, pkid) t", auth.tenant_id.replace('\'', "''"), excl), &[]).await?;
    Ok(Value::Array(list.iter().map(area_json).collect()))
}

async fn area_validate_parent(conn: &mut sqlx::PgConnection, auth: &AuthContext, parent_area_id: i64, exclude: i64) -> Result<i32, ApiError> {
    if parent_area_id == 0 { return Ok(1); }
    let p = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT pkid, area_id, layered, area_name FROM sys_dic_area WHERE tenant_id=$1 AND area_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(parent_area_id.to_string())]).await?;
    let Some(p) = p else { return Err(bad("上级区域不存在")); };
    if exclude > 0 && p.get("pkid").and_then(as_i64) == Some(exclude) { return Err(bad("上级区域不能选择自己")); }
    // 防环：沿 parent_area_id 向上检查是否回到自身 area_id
    if exclude > 0 {
        let self_area = util::one(conn, "SELECT to_json(area_id)::text FROM sys_dic_area WHERE tenant_id=$1 AND pkid=CAST($2 AS bigint) LIMIT 1", &[util::opt(&auth.tenant_id), util::opt(exclude.to_string())]).await?.and_then(|v| as_i64(&v)).unwrap_or(0);
        let mut cur = parent_area_id; let mut guard = 0;
        while cur != 0 && guard < 200 {
            if cur == self_area { return Err(bad("上级区域不能选择自己的下级区域")); }
            cur = util::one(conn, "SELECT to_json(parent_area_id)::text FROM sys_dic_area WHERE tenant_id=$1 AND area_id=CAST($2 AS bigint) LIMIT 1", &[util::opt(&auth.tenant_id), util::opt(cur.to_string())]).await?.and_then(|v| as_i64(&v)).unwrap_or(0);
            guard += 1;
        }
    }
    Ok(p.get("layered").and_then(as_i64).unwrap_or(0) as i32 + 1)
}

async fn area_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let area_id = b_i64(body, &["areaId", "area_id"]).ok_or_else(|| bad("areaId 不能为空"))?;
    if area_id <= 0 { return Err(bad("areaId 必须为正整数")); }
    let name = b_str(body, &["areaName", "area_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("areaName 不能为空")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    if count(conn, &format!("SELECT COUNT(*) FROM sys_dic_area WHERE tenant_id='{tenant}' AND area_id={area_id}"), &[]).await > 0 { return Err(bad("区域编码已存在")); }
    let parent = b_i64(body, &["parentAreaId", "parent_area_id"]).unwrap_or(0);
    let layered = area_validate_parent(conn, auth, parent, 0).await?;
    let sort = b_i64(body, &["sort"]).unwrap_or(0) as i32;
    let lat = b_str(body, &["lat"]); let lng = b_str(body, &["lng"]);
    let address = b_str(body, &["address"]);
    let pkid: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(pkid),0)+1 FROM sys_dic_area").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_dic_area(pkid, area_id, parent_area_id, area_name, lat, lng, layered, sort, address, tenant_id, del_flag, create_by, create_time, update_by, update_time) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'0',$11,now(),$11,now())")
        .bind(pkid).bind(area_id).bind(parent).bind(&name).bind(&lat).bind(&lng).bind(layered).bind(sort).bind(&address).bind(&auth.tenant_id).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"pkid": pkid, "areaId": area_id, "layered": layered}))
}

async fn area_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let pkid = b_i64(body, &["pkid", "id"]).ok_or_else(|| bad("pkid 不能为空"))?;
    let Some(cur) = area_row(conn, auth, pkid).await? else { return Err(not_found()); };
    let area_id = b_i64(body, &["areaId", "area_id"]).unwrap_or_else(|| cur.get("areaId").and_then(as_i64).unwrap_or(0));
    if area_id <= 0 { return Err(bad("areaId 必须为正整数")); }
    let tenant = auth.tenant_id.replace('\'', "''");
    if count(conn, &format!("SELECT COUNT(*) FROM sys_dic_area WHERE tenant_id='{tenant}' AND area_id={area_id} AND pkid<>{pkid}"), &[]).await > 0 { return Err(bad("区域编码已存在")); }
    let name = b_str(body, &["areaName", "area_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| cur.get("areaName").and_then(Value::as_str).unwrap_or("").to_string());
    let parent = b_i64(body, &["parentAreaId", "parent_area_id"]).unwrap_or_else(|| cur.get("parentAreaId").and_then(as_i64).unwrap_or(0));
    let old_layered = cur.get("layered").and_then(as_i64).unwrap_or(1) as i32;
    let new_layered = if parent != cur.get("parentAreaId").and_then(as_i64).unwrap_or(0) { area_validate_parent(conn, auth, parent, pkid).await? } else { old_layered };
    let sort = b_i64(body, &["sort"]).map(|x| x as i32);
    let lat = b_str(body, &["lat"]); let lng = b_str(body, &["lng"]); let address = b_str(body, &["address"]);
    let old_area_id = cur.get("areaId").and_then(as_i64).unwrap_or(0);
    sqlx::query("UPDATE sys_dic_area SET area_id=$1, parent_area_id=$2, area_name=$3, lat=COALESCE($4,lat), lng=COALESCE($5,lng), layered=$6, sort=COALESCE($7,sort), address=COALESCE($8,address), update_by=$9, update_time=now() WHERE tenant_id=$10 AND pkid=$11")
        .bind(area_id).bind(parent).bind(&name).bind(&lat).bind(&lng).bind(new_layered).bind(sort).bind(&address).bind(auth.user_id).bind(&auth.tenant_id).bind(pkid)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    if area_id != old_area_id {
        // 子区域 parent_area_id 跟随 area_id 变化
        sqlx::query("UPDATE sys_dic_area SET parent_area_id=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND parent_area_id=$4")
            .bind(area_id).bind(auth.user_id).bind(&auth.tenant_id).bind(old_area_id).execute(&mut *conn).await.map_err(ApiError::from)?;
    }
    if new_layered != old_layered {
        let delta = new_layered - old_layered;
        sqlx::query("UPDATE sys_dic_area SET layered = layered + $1 WHERE tenant_id=$2 AND COALESCE(del_flag,'0')='0' AND parent_area_id=$3").bind(delta).bind(&auth.tenant_id).bind(area_id).execute(&mut *conn).await.map_err(ApiError::from)?;
    }
    Ok(Value::Null)
}

async fn area_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("区域ID无效")); }
    for pk in &list {
        let Some(a) = area_row(conn, auth, *pk).await? else { continue; };
        let aid = a.get("areaId").and_then(as_i64).unwrap_or(0);
        if count(conn, &format!("SELECT COUNT(*) FROM sys_dic_area WHERE tenant_id='{}' AND parent_area_id={aid} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''")), &[]).await > 0 {
            return Err(bad(&format!("存在下级区域不允许删除: {aid}")));
        }
    }
    let mut deleted = 0i64;
    for pk in &list {
        let n = sqlx::query("UPDATE sys_dic_area SET del_flag='2', update_by=$1, update_time=now() WHERE tenant_id=$2 AND pkid=$3 AND COALESCE(del_flag,'0')='0'")
            .bind(auth.user_id).bind(&auth.tenant_id).bind(*pk).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}


fn dict_type_json(x: &Value) -> Value {
    json!({
        "dictId": x.get("dict_id"), "tenantId": x.get("tenant_id"), "dictName": x.get("dict_name"),
        "dictType": x.get("dict_type"), "createTime": x.get("create_time"), "remark": x.get("remark")
    })
}

fn dict_data_json(x: &Value) -> Value {
    json!({
        "dictCode": x.get("dict_code"), "tenantId": x.get("tenant_id"), "dictSort": x.get("dict_sort"),
        "dictLabel": x.get("dict_label"), "dictValue": x.get("dict_value"), "dictType": x.get("dict_type"),
        "cssClass": x.get("css_class"), "listClass": x.get("list_class"), "isDefault": x.get("is_default"),
        "createTime": x.get("create_time"), "remark": x.get("remark")
    })
}

async fn dict_type_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT dict_id, tenant_id, dict_name, dict_type, create_time, remark FROM sys_dict_type WHERE tenant_id=$1 AND dict_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    Ok(r.map(|x| dict_type_json(&x)))
}

async fn dict_type_exists(conn: &mut sqlx::PgConnection, auth: &AuthContext, dt: &str) -> Result<bool, ApiError> {
    let r = util::one(conn, "SELECT to_json(COUNT(*))::text FROM sys_dict_type WHERE tenant_id=$1 AND dict_type=$2", &[util::opt(&auth.tenant_id), util::opt(dt)]).await?;
    Ok(r.and_then(|v| as_i64(&v)).unwrap_or(0) > 0)
}

async fn dict_data_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, code: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT dict_code, tenant_id, dict_sort, dict_label, dict_value, dict_type, css_class, list_class, is_default, create_time, remark FROM sys_dict_data WHERE tenant_id=$1 AND dict_code=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(code.to_string())]).await?;
    Ok(r.map(|x| dict_data_json(&x)))
}

async fn dict_type_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match dict_type_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn dict_type_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    let name = qp(query, "dictName"); if !name.is_empty() { w.push_str(&format!(" AND dict_name ILIKE '%{}%'", name.replace('\'', "''"))); }
    let dt = qp(query, "dictType"); if !dt.is_empty() { w.push_str(&format!(" AND dict_type ILIKE '%{}%'", dt.replace('\'', "''"))); }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_dict_type {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT dict_id, tenant_id, dict_name, dict_type, create_time, remark FROM sys_dict_type {} ORDER BY dict_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.iter().map(dict_type_json).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn dict_type_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let v = dict_type_list(conn, auth, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    let items = v.get("items").cloned().unwrap_or(json!([])); let total = items.as_array().map(|a| a.len()).unwrap_or(0);
    Ok(json!({"fileName": "dict_type_export.json", "contentType": "application/json", "total": total, "rows": items, "columns": ["dictId","dictName","dictType","remark","createTime"]}))
}

async fn dict_type_optionselect(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dict_id, dict_name, dict_type FROM sys_dict_type WHERE tenant_id=$1 ORDER BY dict_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let items: Vec<Value> = list.iter().map(|x| json!({"dictId": x.get("dict_id"), "dictName": x.get("dict_name"), "dictType": x.get("dict_type")})).collect();
    Ok(Value::Array(items))
}

async fn dict_type_refresh(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let _ = count(conn, "SELECT COUNT(*) FROM sys_dict_type WHERE tenant_id=$1", &[util::opt(&auth.tenant_id)]).await;
    Ok(json!({"refreshed": true}))
}

fn valid_dict_type(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

async fn dict_type_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["dictName", "dict_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let dt = b_str(body, &["dictType", "dict_type"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("dictName 不能为空")); }
    if !valid_dict_type(&dt) { return Err(bad("dictType 不能为空且仅允许字母、数字、下划线、横线（≤100）")); }
    if dict_type_exists(conn, auth, &dt).await? { return Err(bad("字典类型已存在")); }
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(dict_id),0)+1 FROM sys_dict_type").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_dict_type(dict_id, tenant_id, dict_name, dict_type, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,now(),$5,now(),$6)")
        .bind(id).bind(&auth.tenant_id).bind(&name).bind(&dt).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"dictId": id}))
}

async fn dict_type_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["dictId", "dict_id"]).ok_or_else(|| bad("dictId 不能为空"))?;
    let Some(cur) = dict_type_row(conn, auth, id).await? else { return Err(not_found()); };
    let old_dt = cur.get("dictType").and_then(Value::as_str).unwrap_or("").to_string();
    let name = b_str(body, &["dictName", "dict_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let new_dt = b_str(body, &["dictType", "dict_type"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(nd) = &new_dt {
        if !valid_dict_type(nd) { return Err(bad("dictType 格式不正确")); }
        if nd != &old_dt && dict_type_exists(conn, auth, nd).await? { return Err(bad("字典类型已存在")); }
    }
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_dict_type SET dict_name=COALESCE($1,dict_name), dict_type=COALESCE($2,dict_type), remark=COALESCE($3,remark), update_by=$4, update_time=now() WHERE tenant_id=$5 AND dict_id=$6")
        .bind(&name).bind(&new_dt).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    if let Some(nd) = &new_dt {
        if nd != &old_dt {
            sqlx::query("UPDATE sys_dict_data SET dict_type=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND dict_type=$4")
                .bind(nd).bind(auth.user_id).bind(&auth.tenant_id).bind(&old_dt).execute(&mut *conn).await.map_err(ApiError::from)?;
        }
    }
    Ok(Value::Null)
}

async fn dict_type_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("字典ID无效")); }
    for id in &list {
        let Some(t) = dict_type_row(conn, auth, *id).await? else { continue; };
        let dt = t.get("dictType").and_then(Value::as_str).unwrap_or("").replace('\'', "''");
        let n = count(conn, &format!("SELECT COUNT(*) FROM sys_dict_data WHERE tenant_id='{}' AND dict_type='{dt}'", auth.tenant_id.replace('\'', "''")), &[]).await;
        if n > 0 { return Err(bad(&format!("字典类型已分配字典数据不允许删除: {dt}"))); }
    }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("DELETE FROM sys_dict_type WHERE tenant_id=$1 AND dict_id=$2").bind(&auth.tenant_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

fn dict_data_where(auth: &AuthContext, query: &str) -> String {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("dictType", "dict_type"), ("dictLabel", "dict_label"), ("dictValue", "dict_value")] {
        let v = qp(query, k);
        if !v.is_empty() {
            if k == "dictType" { w.push_str(&format!(" AND {col}='{}'", v.replace('\'', "''"))); }
            else { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
        }
    }
    w
}

async fn dict_data_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = dict_data_where(auth, query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_dict_data {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT dict_code, tenant_id, dict_sort, dict_label, dict_value, dict_type, css_class, list_class, is_default, create_time, remark FROM sys_dict_data {} ORDER BY dict_sort NULLS LAST, dict_code LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(dict_data_json).collect(), total, p, s))
}

async fn dict_data_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = dict_data_list_rows(conn, auth, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn dict_data_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = dict_data_list_rows(conn, auth, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    Ok(json!({"fileName": "dict_data_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["dictCode","dictType","dictLabel","dictValue","dictSort","isDefault","remark"]}))
}

async fn dict_data_by_type(conn: &mut sqlx::PgConnection, auth: &AuthContext, dt: &str) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT dict_code, tenant_id, dict_sort, dict_label, dict_value, dict_type, css_class, list_class, is_default, create_time, remark FROM sys_dict_data WHERE tenant_id=$1 AND dict_type=$2 ORDER BY dict_sort NULLS LAST, dict_code) t", &[util::opt(&auth.tenant_id), util::opt(dt)]).await?;
    Ok(Value::Array(list.iter().map(dict_data_json).collect()))
}

async fn dict_data_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, code: &str) -> Result<Value, ApiError> {
    let code: i64 = code.parse().map_err(|_| not_found())?;
    match dict_data_row(conn, auth, code).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn dict_data_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let label = b_str(body, &["dictLabel", "dict_label"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let val = b_str(body, &["dictValue", "dict_value"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let dt = b_str(body, &["dictType", "dict_type"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if label.is_empty() { return Err(bad("dictLabel 不能为空")); }
    if val.is_empty() { return Err(bad("dictValue 不能为空")); }
    if dt.is_empty() { return Err(bad("dictType 不能为空")); }
    if !dict_type_exists(conn, auth, &dt).await? { return Err(bad("字典类型不存在")); }
    if count(conn, "SELECT COUNT(*) FROM sys_dict_data WHERE tenant_id=$1 AND dict_type=$2 AND dict_value=$3", &[util::opt(&auth.tenant_id), util::opt(&dt), util::opt(&val)]).await > 0 { return Err(bad("同一字典类型下 dictValue 已存在")); }
    let sort = b_i64(body, &["dictSort", "dict_sort"]).unwrap_or(0) as i32;
    let is_default = b_flag(body, &["isDefault", "is_default"], "N").to_uppercase();
    if is_default != "Y" && is_default != "N" { return Err(bad("isDefault 仅支持 Y / N")); }
    let css = b_str(body, &["cssClass", "css_class"]); let list_class = b_str(body, &["listClass", "list_class"]);
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let code: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(dict_code),0)+1 FROM sys_dict_data").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_dict_data(dict_code, tenant_id, dict_sort, dict_label, dict_value, dict_type, css_class, list_class, is_default, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,now(),$10,now(),$11)")
        .bind(code).bind(&auth.tenant_id).bind(sort).bind(&label).bind(&val).bind(&dt).bind(&css).bind(&list_class).bind(&is_default).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"dictCode": code}))
}

async fn dict_data_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let code = b_i64(body, &["dictCode", "dict_code"]).ok_or_else(|| bad("dictCode 不能为空"))?;
    let Some(cur) = dict_data_row(conn, auth, code).await? else { return Err(not_found()); };
    let label = b_str(body, &["dictLabel", "dict_label"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let val = b_str(body, &["dictValue", "dict_value"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let dt = b_str(body, &["dictType", "dict_type"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let new_val = val.clone().unwrap_or_else(|| cur.get("dictValue").and_then(Value::as_str).unwrap_or("").to_string());
    let new_dt = dt.clone().unwrap_or_else(|| cur.get("dictType").and_then(Value::as_str).unwrap_or("").to_string());
    if let Some(d) = &dt { if !dict_type_exists(conn, auth, d).await? { return Err(bad("字典类型不存在")); } }
    if count(conn, "SELECT COUNT(*) FROM sys_dict_data WHERE tenant_id=$1 AND dict_type=$2 AND dict_value=$3 AND dict_code<>CAST($4 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&new_dt), util::opt(&new_val), util::opt(code.to_string())]).await > 0 {
        return Err(bad("同一字典类型下 dictValue 已存在"));
    }
    let sort = b_i64(body, &["dictSort", "dict_sort"]).map(|x| x as i32);
    let is_default = if body.get("isDefault").is_some() || body.get("is_default").is_some() { let v = b_flag(body, &["isDefault", "is_default"], "N").to_uppercase(); if v != "Y" && v != "N" { return Err(bad("isDefault 仅支持 Y / N")); } Some(v) } else { None };
    let css = b_str(body, &["cssClass", "css_class"]); let list_class = b_str(body, &["listClass", "list_class"]); let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_dict_data SET dict_sort=COALESCE($1,dict_sort), dict_label=COALESCE($2,dict_label), dict_value=COALESCE($3,dict_value), dict_type=COALESCE($4,dict_type), css_class=COALESCE($5,css_class), list_class=COALESCE($6,list_class), is_default=COALESCE($7,is_default), remark=COALESCE($8,remark), update_by=$9, update_time=now() WHERE tenant_id=$10 AND dict_code=$11")
        .bind(sort).bind(&label).bind(&val).bind(&dt).bind(&css).bind(&list_class).bind(&is_default).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(code)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn dict_data_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("字典数据ID无效")); }
    let mut deleted = 0i64;
    for code in &list {
        let n = sqlx::query("DELETE FROM sys_dict_data WHERE tenant_id=$1 AND dict_code=$2").bind(&auth.tenant_id).bind(*code).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}


fn config_json(x: &Value) -> Value {
    json!({
        "configId": x.get("config_id"), "tenantId": x.get("tenant_id"), "configName": x.get("config_name"),
        "configKey": x.get("config_key"), "configValue": x.get("config_value"), "configType": x.get("config_type"),
        "createTime": x.get("create_time"), "remark": x.get("remark")
    })
}

async fn config_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT config_id, tenant_id, config_name, config_key, config_value, config_type, create_time, remark FROM sys_config WHERE tenant_id=$1 AND config_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    Ok(r.map(|x| config_json(&x)))
}

async fn config_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match config_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn config_get_by_key(conn: &mut sqlx::PgConnection, auth: &AuthContext, key: &str) -> Result<Value, ApiError> {
    let key = percent_decode(key);
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT config_id, tenant_id, config_name, config_key, config_value, config_type, create_time, remark FROM sys_config WHERE tenant_id=$1 AND config_key=$2 LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&key)]).await?;
    match r { Some(x) => Ok(config_json(&x)), None => Err(not_found()) }
}

fn config_where(auth: &AuthContext, query: &str) -> String {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("configName", "config_name"), ("configKey", "config_key"), ("configValue", "config_value")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    let ct = qp(query, "configType"); if !ct.is_empty() { w.push_str(&format!(" AND config_type='{}'", ct.replace('\'', "''"))); }
    w
}

async fn config_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = config_where(auth, query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_config {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT config_id, tenant_id, config_name, config_key, config_value, config_type, create_time, remark FROM sys_config {} ORDER BY config_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(config_json).collect(), total, p, s))
}

async fn config_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = config_list_rows(conn, auth, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn config_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = config_list_rows(conn, auth, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    Ok(json!({"fileName": "config_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["configId","configName","configKey","configValue","configType","remark","createTime"]}))
}

fn valid_config_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

async fn config_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["configName", "config_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let key = b_str(body, &["configKey", "config_key"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("configName 不能为空")); }
    if !valid_config_key(&key) { return Err(bad("configKey 不能为空且仅允许字母、数字、点、下划线、横线（≤100）")); }
    let val = b_str(body, &["configValue", "config_value"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if val.is_empty() { return Err(bad("configValue 不能为空")); }
    let ct = b_flag(body, &["configType", "config_type"], "N").to_uppercase();
    if ct != "Y" && ct != "N" { return Err(bad("configType 仅支持 Y / N")); }
    if count(conn, "SELECT COUNT(*) FROM sys_config WHERE tenant_id=$1 AND config_key=$2", &[util::opt(&auth.tenant_id), util::opt(&key)]).await > 0 { return Err(bad("参数键名已存在")); }
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(config_id),0)+1 FROM sys_config").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_config(config_id, tenant_id, config_name, config_key, config_value, config_type, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,$5,$6,$7,now(),$7,now(),$8)")
        .bind(id).bind(&auth.tenant_id).bind(&name).bind(&key).bind(&val).bind(&ct).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"configId": id}))
}

async fn config_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["configId", "config_id"]).ok_or_else(|| bad("configId 不能为空"))?;
    let Some(cur) = config_row(conn, auth, id).await? else { return Err(not_found()); };
    let name = b_str(body, &["configName", "config_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let key = b_str(body, &["configKey", "config_key"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(k) = &key {
        if !valid_config_key(k) { return Err(bad("configKey 格式不正确")); }
        if k != cur.get("configKey").and_then(Value::as_str).unwrap_or("") && count(conn, "SELECT COUNT(*) FROM sys_config WHERE tenant_id=$1 AND config_key=$2", &[util::opt(&auth.tenant_id), util::opt(k)]).await > 0 {
            return Err(bad("参数键名已存在"));
        }
    }
    let val = b_str(body, &["configValue", "config_value"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let ct = if body.get("configType").is_some() || body.get("config_type").is_some() { let v = b_flag(body, &["configType", "config_type"], "N").to_uppercase(); if v != "Y" && v != "N" { return Err(bad("configType 仅支持 Y / N")); } Some(v) } else { None };
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_config SET config_name=COALESCE($1,config_name), config_key=COALESCE($2,config_key), config_value=COALESCE($3,config_value), config_type=COALESCE($4,config_type), remark=COALESCE($5,remark), update_by=$6, update_time=now() WHERE tenant_id=$7 AND config_id=$8")
        .bind(&name).bind(&key).bind(&val).bind(&ct).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn config_update_by_key(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let key = b_str(body, &["configKey", "config_key"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if !valid_config_key(&key) { return Err(bad("configKey 不能为空")); }
    let val = b_str(body, &["configValue", "config_value"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if val.is_empty() { return Err(bad("configValue 不能为空")); }
    let n = sqlx::query("UPDATE sys_config SET config_value=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND config_key=$4")
        .bind(&val).bind(auth.user_id).bind(&auth.tenant_id).bind(&key).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
    if n == 0 { return Err(not_found()); }
    Ok(Value::Null)
}

async fn config_refresh(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let _ = count(conn, "SELECT COUNT(*) FROM sys_config WHERE tenant_id=$1", &[util::opt(&auth.tenant_id)]).await;
    Ok(json!({"refreshed": true}))
}

async fn config_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("参数ID无效")); }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("DELETE FROM sys_config WHERE tenant_id=$1 AND config_id=$2").bind(&auth.tenant_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

fn notice_json(x: &Value) -> Value {
    json!({
        "noticeId": x.get("notice_id"), "tenantId": x.get("tenant_id"), "noticeTitle": x.get("notice_title"),
        "noticeType": x.get("notice_type"), "noticeContent": x.get("notice_content"), "status": x.get("status"),
        "createTime": x.get("create_time"), "remark": x.get("remark")
    })
}

const NOTICE_SELECT: &str = "SELECT notice_id, tenant_id, notice_title, notice_type, convert_from(COALESCE(notice_content,''::bytea),'UTF8') AS notice_content, status, create_time, remark FROM sys_notice";

async fn notice_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, &format!("SELECT row_to_json(t)::text FROM ({} WHERE tenant_id=$1 AND notice_id=CAST($2 AS bigint) LIMIT 1) t", NOTICE_SELECT), &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    Ok(r.map(|x| notice_json(&x)))
}

async fn notice_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match notice_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn notice_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    let kw = qp(query, "noticeTitle"); if !kw.is_empty() { w.push_str(&format!(" AND notice_title ILIKE '%{}%'", kw.replace('\'', "''"))); }
    let nt = qp(query, "noticeType"); if !nt.is_empty() { w.push_str(&format!(" AND notice_type='{}'", nt.replace('\'', "''"))); }
    let stf = qp(query, "status"); if !stf.is_empty() { w.push_str(&format!(" AND status='{}'", stf.replace('\'', "''"))); }
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_notice {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM ({} {} ORDER BY notice_id DESC LIMIT {s} OFFSET {offset}) t", NOTICE_SELECT, w), &[]).await?;
    let items: Vec<Value> = list.iter().map(notice_json).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn notice_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let title = b_str(body, &["noticeTitle", "notice_title"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if title.is_empty() { return Err(bad("noticeTitle 不能为空")); }
    if title.chars().count() > 100 { return Err(bad("noticeTitle 不能超过100个字符")); }
    let ntype = b_str(body, &["noticeType", "notice_type"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if ntype.is_empty() { return Err(bad("noticeType 不能为空")); }
    let content = b_str(body, &["noticeContent", "notice_content"]).unwrap_or_default();
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("公告状态仅支持 0 正常 / 1 关闭")); }
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(notice_id),0)+1 FROM sys_notice").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_notice(notice_id, tenant_id, notice_title, notice_type, notice_content, status, create_by, create_time, update_by, update_time, remark) VALUES ($1,$2,$3,$4,convert_to($5,'UTF8'),$6,$7,now(),$7,now(),$8)")
        .bind(id).bind(&auth.tenant_id).bind(&title).bind(&ntype).bind(&content).bind(&status).bind(auth.user_id).bind(&remark)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"noticeId": id}))
}

async fn notice_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["noticeId", "notice_id"]).ok_or_else(|| bad("noticeId 不能为空"))?;
    if notice_row(conn, auth, id).await?.is_none() { return Err(not_found()); }
    let title = b_str(body, &["noticeTitle", "notice_title"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(t) = &title { if t.chars().count() > 100 { return Err(bad("noticeTitle 不能超过100个字符")); } }
    let ntype = b_str(body, &["noticeType", "notice_type"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let has_content = body.get("noticeContent").is_some() || body.get("notice_content").is_some();
    let content = b_str(body, &["noticeContent", "notice_content"]);
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("公告状态仅支持 0 正常 / 1 关闭")); } Some(s) } else { None };
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_notice SET notice_title=COALESCE($1,notice_title), notice_type=COALESCE($2,notice_type), notice_content=CASE WHEN $3 THEN convert_to(COALESCE($4,''),'UTF8') ELSE notice_content END, status=COALESCE($5,status), remark=COALESCE($6,remark), update_by=$7, update_time=now() WHERE tenant_id=$8 AND notice_id=$9")
        .bind(&title).bind(&ntype).bind(has_content).bind(&content).bind(&status).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn notice_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("公告ID无效")); }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("DELETE FROM sys_notice WHERE tenant_id=$1 AND notice_id=$2").bind(&auth.tenant_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

async fn app_notice_latest(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let r = util::one(conn, &format!("SELECT row_to_json(t)::text FROM ({} WHERE tenant_id=$1 AND status='0' ORDER BY notice_id DESC LIMIT 1) t", NOTICE_SELECT), &[util::opt(&auth.tenant_id)]).await?;
    Ok(r.map(|x| notice_json(&x)).unwrap_or(Value::Null))
}

async fn app_agreement_agreed(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let key = qp(query, "agreementKey");
    let mut w = format!("WHERE tenant_id='{}' AND user_id={} AND COALESCE(del_flag,'0')='0'", auth.tenant_id.replace('\'', "''"), auth.user_id);
    if !key.is_empty() { w.push_str(&format!(" AND agreement_key='{}'", key.replace('\'', "''"))); }
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT id, tenant_id, user_id, agreement_key, agreement_version, agree_time, remark FROM app_user_agreement {} ORDER BY agree_time DESC NULLS LAST, id DESC) t", w), &[]).await?;
    let items: Vec<Value> = list.iter().map(|x| json!({
        "id": x.get("id"), "agreementKey": x.get("agreement_key"), "agreementVersion": x.get("agreement_version"),
        "agreeTime": x.get("agree_time"), "remark": x.get("remark")
    })).collect();
    Ok(Value::Array(items))
}


// ==================== Day 174 租户与租户套餐 ====================

fn tenant_json(x: &Value) -> Value {
    json!({
        "id": x.get("id"), "tenantId": x.get("tenant_id"), "contactUserName": x.get("contact_user_name"),
        "contactPhone": x.get("contact_phone"), "companyName": x.get("company_name"),
        "licenseNumber": x.get("license_number"), "address": x.get("address"), "intro": x.get("intro"),
        "domain": x.get("domain"), "remark": x.get("remark"), "packageId": x.get("package_id"),
        "packageName": x.get("package_name"), "expireTime": x.get("expire_time"),
        "accountCount": x.get("account_count"), "status": x.get("status"), "createTime": x.get("create_time")
    })
}

const TENANT_SELECT: &str = "SELECT t.id, t.tenant_id, t.contact_user_name, t.contact_phone, t.company_name, t.license_number, t.address, t.intro, t.domain, t.remark, t.package_id, p.package_name, t.expire_time, t.account_count, t.status, t.create_time FROM sys_tenant t LEFT JOIN sys_tenant_package p ON p.package_id=t.package_id";

async fn tenant_row(conn: &mut sqlx::PgConnection, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, &format!("SELECT row_to_json(t)::text FROM ({} WHERE t.id=CAST($1 AS bigint) AND COALESCE(t.del_flag,'0')<>'2' LIMIT 1) t", TENANT_SELECT), &[util::opt(id.to_string())]).await?;
    Ok(r.map(|x| tenant_json(&x)))
}

async fn tenant_get(conn: &mut sqlx::PgConnection, _auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match tenant_row(conn, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

fn tenant_where(query: &str) -> String {
    let mut w = "WHERE COALESCE(t.del_flag,'0')<>'2'".to_string();
    for (k, col) in [("tenantId", "t.tenant_id"), ("companyName", "t.company_name"), ("contactUserName", "t.contact_user_name"), ("domain", "t.domain")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    let st = qp(query, "status"); if !st.is_empty() { w.push_str(&format!(" AND t.status='{}'", st.replace('\'', "''"))); }
    let pk = qp(query, "packageId"); if !pk.is_empty() { w.push_str(&format!(" AND t.package_id={}", pk.parse::<i64>().unwrap_or(-1))); }
    w
}

async fn tenant_list_rows(conn: &mut sqlx::PgConnection, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = tenant_where(query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_tenant t {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(x)::text FROM ({} {} ORDER BY t.id LIMIT {s} OFFSET {offset}) x", TENANT_SELECT, w), &[]).await?;
    Ok((list.iter().map(tenant_json).collect(), total, p, s))
}

async fn tenant_list(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = tenant_list_rows(conn, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn tenant_export(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = tenant_list_rows(conn, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    Ok(json!({"fileName": "tenant_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["id","tenantId","companyName","contactUserName","contactPhone","packageId","packageName","accountCount","status","expireTime"]}))
}

async fn pkg_row(conn: &mut sqlx::PgConnection, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT package_id, package_name, menu_ids, remark, menu_check_strictly, status, create_time FROM sys_tenant_package WHERE package_id=CAST($1 AS bigint) AND COALESCE(del_flag,'0')<>'2' LIMIT 1) t", &[util::opt(id.to_string())]).await?;
    Ok(r.map(|x| json!({
        "packageId": x.get("package_id"), "packageName": x.get("package_name"), "menuIds": x.get("menu_ids"),
        "remark": x.get("remark"), "menuCheckStrictly": as_i64(x.get("menu_check_strictly").unwrap_or(&json!(1))).unwrap_or(1) != 0,
        "status": x.get("status"), "createTime": x.get("create_time")
    })))
}

async fn pkg_get(conn: &mut sqlx::PgConnection, _auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match pkg_row(conn, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

async fn pkg_exists(conn: &mut sqlx::PgConnection, id: i64) -> Result<bool, ApiError> {
    Ok(count(conn, &format!("SELECT COUNT(*) FROM sys_tenant_package WHERE package_id={id} AND COALESCE(del_flag,'0')<>'2'"), &[]).await > 0)
}

fn pkg_menu_ids(body: &Value) -> Option<String> {
    let v = body.get("menuIds").or_else(|| body.get("menu_ids"))?;
    match v {
        Value::Array(a) => Some(a.iter().map(|x| match x { Value::String(s) => s.clone(), other => other.to_string() }).collect::<Vec<_>>().join(",")),
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn pkg_where(query: &str) -> String {
    let mut w = "WHERE COALESCE(del_flag,'0')<>'2'".to_string();
    let name = qp(query, "packageName"); if !name.is_empty() { w.push_str(&format!(" AND package_name ILIKE '%{}%'", name.replace('\'', "''"))); }
    let st = qp(query, "status"); if !st.is_empty() { w.push_str(&format!(" AND status='{}'", st.replace('\'', "''"))); }
    w
}

async fn pkg_list_rows(conn: &mut sqlx::PgConnection, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = pkg_where(query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_tenant_package {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT package_id, package_name, menu_ids, remark, menu_check_strictly, status, create_time FROM sys_tenant_package {} ORDER BY package_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.iter().map(|x| json!({
        "packageId": x.get("package_id"), "packageName": x.get("package_name"), "menuIds": x.get("menu_ids"),
        "remark": x.get("remark"), "menuCheckStrictly": as_i64(x.get("menu_check_strictly").unwrap_or(&json!(1))).unwrap_or(1) != 0,
        "status": x.get("status"), "createTime": x.get("create_time")
    })).collect();
    Ok((items, total, p, s))
}

async fn pkg_list(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = pkg_list_rows(conn, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn pkg_select_list(conn: &mut sqlx::PgConnection, _auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT package_id, package_name FROM sys_tenant_package WHERE COALESCE(del_flag,'0')<>'2' AND status='0' ORDER BY package_id) t", &[]).await?;
    Ok(Value::Array(list.iter().map(|x| json!({"packageId": x.get("package_id"), "packageName": x.get("package_name")})).collect()))
}

async fn pkg_export(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = pkg_list_rows(conn, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    Ok(json!({"fileName": "tenant_package_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["packageId","packageName","menuIds","menuCheckStrictly","status","remark"]}))
}

fn name_exists_sql(name: &str) -> String { name.replace('\'', "''") }

async fn pkg_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let name = b_str(body, &["packageName", "package_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if name.is_empty() { return Err(bad("packageName 不能为空")); }
    if count(conn, &format!("SELECT COUNT(*) FROM sys_tenant_package WHERE COALESCE(del_flag,'0')<>'2' AND package_name='{}'", name_exists_sql(&name)), &[]).await > 0 { return Err(bad("套餐名称已存在")); }
    let menu_ids = pkg_menu_ids(body).unwrap_or_default();
    let strict = if b_flag(body, &["menuCheckStrictly", "menu_check_strictly"], "1") == "0" { 0i16 } else { 1i16 };
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("套餐状态仅支持 0 正常 / 1 停用")); }
    let remark = b_str(body, &["remark"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(package_id),0)+1 FROM sys_tenant_package").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_tenant_package(package_id, package_name, menu_ids, remark, menu_check_strictly, status, del_flag, create_by, create_time, update_by, update_time) VALUES ($1,$2,$3,$4,$5,$6,'0',$7,now(),$7,now())")
        .bind(id).bind(&name).bind(&menu_ids).bind(&remark).bind(strict).bind(&status).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"packageId": id}))
}

async fn pkg_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["packageId", "package_id"]).ok_or_else(|| bad("packageId 不能为空"))?;
    let Some(cur) = pkg_row(conn, id).await? else { return Err(not_found()); };
    let name = b_str(body, &["packageName", "package_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(n) = &name {
        if n != cur.get("packageName").and_then(Value::as_str).unwrap_or("") && count(conn, &format!("SELECT COUNT(*) FROM sys_tenant_package WHERE COALESCE(del_flag,'0')<>'2' AND package_name='{}' AND package_id<>{id}", name_exists_sql(n)), &[]).await > 0 {
            return Err(bad("套餐名称已存在"));
        }
    }
    let menu_ids = pkg_menu_ids(body);
    let strict = if body.get("menuCheckStrictly").is_some() || body.get("menu_check_strictly").is_some() {
        Some(if b_flag(body, &["menuCheckStrictly", "menu_check_strictly"], "1") == "0" { 0i16 } else { 1i16 })
    } else { None };
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("套餐状态仅支持 0 正常 / 1 停用")); } Some(s) } else { None };
    let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_tenant_package SET package_name=COALESCE($1,package_name), menu_ids=COALESCE($2,menu_ids), remark=COALESCE($3,remark), menu_check_strictly=COALESCE($4,menu_check_strictly), status=COALESCE($5,status), update_by=$6, update_time=now() WHERE package_id=$7")
        .bind(&name).bind(&menu_ids).bind(&remark).bind(strict).bind(&status).bind(auth.user_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn pkg_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["packageId", "package_id"]).ok_or_else(|| bad("packageId 不能为空"))?;
    if pkg_row(conn, id).await?.is_none() { return Err(not_found()); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("套餐状态仅支持 0 正常 / 1 停用")); }
    sqlx::query("UPDATE sys_tenant_package SET status=$1, update_by=$2, update_time=now() WHERE package_id=$3").bind(&status).bind(auth.user_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn pkg_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("套餐ID无效")); }
    for id in &list {
        if pkg_row(conn, *id).await?.is_none() { continue; }
        if count(conn, &format!("SELECT COUNT(*) FROM sys_tenant WHERE package_id={id} AND COALESCE(del_flag,'0')<>'2'"), &[]).await > 0 {
            return Err(bad(&format!("套餐已分配给租户不允许删除: {id}")));
        }
    }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("UPDATE sys_tenant_package SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE package_id=$2 AND COALESCE(del_flag,'0')<>'2'")
            .bind(auth.user_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

fn valid_tenant_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 30 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn valid_expire(s: &str) -> bool {
    s.len() >= 10 && s.chars().take(10).enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

async fn tenant_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let company = b_str(body, &["companyName", "company_name"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let tid = b_str(body, &["tenantId", "tenant_id"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if company.is_empty() { return Err(bad("companyName 不能为空")); }
    if !valid_tenant_id(&tid) { return Err(bad("tenantId 不能为空且仅允许字母、数字、下划线、横线（≤30）")); }
    if count(conn, "SELECT COUNT(*) FROM sys_tenant WHERE tenant_id=$1", &[util::opt(&tid)]).await > 0 { return Err(bad("租户账号已存在")); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("租户状态仅支持 0 正常 / 1 停用")); }
    let account_count = b_i64(body, &["accountCount", "account_count"]).unwrap_or(-1);
    if account_count < -1 { return Err(bad("accountCount 不能小于 -1")); }
    let package_id = b_i64(body, &["packageId", "package_id"]).unwrap_or(0);
    if package_id > 0 && !pkg_exists(conn, package_id).await? { return Err(bad("租户套餐不存在")); }
    let expire = b_str(body, &["expireTime", "expire_time"]).unwrap_or_default();
    if !expire.is_empty() && !valid_expire(&expire) { return Err(bad("expireTime 格式应为 YYYY-MM-DD...")); }
    let get_s = |keys: &[&str]| b_str(body, keys);
    let contact = get_s(&["contactUserName", "contact_user_name"]);
    let phone = get_s(&["contactPhone", "contact_phone"]);
    let license = get_s(&["licenseNumber", "license_number"]);
    let address = get_s(&["address"]); let intro = get_s(&["intro"]); let domain = get_s(&["domain"]);
    let remark = get_s(&["remark"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id),0)+1 FROM sys_tenant").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_tenant(id, tenant_id, contact_user_name, contact_phone, company_name, license_number, address, intro, domain, remark, package_id, expire_time, account_count, status, del_flag, create_by, create_time, update_by, update_time) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,NULLIF($11,0),CAST(NULLIF($12,'') AS timestamptz),$13,$14,'0',$15,now(),$15,now())")
        .bind(id).bind(&tid).bind(&contact).bind(&phone).bind(&company).bind(&license).bind(&address).bind(&intro).bind(&domain).bind(&remark)
        .bind(package_id).bind(&expire).bind(account_count as i32).bind(&status).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"id": id, "tenantId": tid}))
}

async fn tenant_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["id"]).ok_or_else(|| bad("id 不能为空"))?;
    let Some(cur) = tenant_row(conn, id).await? else { return Err(not_found()); };
    if let Some(tid) = b_str(body, &["tenantId", "tenant_id"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
        if tid != cur.get("tenantId").and_then(Value::as_str).unwrap_or("") { return Err(bad("租户账号 tenantId 创建后不可修改")); }
    }
    let company = b_str(body, &["companyName", "company_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("租户状态仅支持 0 正常 / 1 停用")); } if id == 1 && s == "1" { return Err(bad("默认租户不允许停用")); } Some(s) } else { None };
    let account_count = b_i64(body, &["accountCount", "account_count"]);
    if let Some(n) = account_count { if n < -1 { return Err(bad("accountCount 不能小于 -1")); } }
    let package_id = b_i64(body, &["packageId", "package_id"]);
    if let Some(p) = package_id { if p > 0 && !pkg_exists(conn, p).await? { return Err(bad("租户套餐不存在")); } }
    let expire = b_str(body, &["expireTime", "expire_time"]);
    if let Some(e) = &expire { if !e.is_empty() && !valid_expire(e) { return Err(bad("expireTime 格式应为 YYYY-MM-DD...")); } }
    let contact = b_str(body, &["contactUserName", "contact_user_name"]);
    let phone = b_str(body, &["contactPhone", "contact_phone"]);
    let license = b_str(body, &["licenseNumber", "license_number"]);
    let address = b_str(body, &["address"]); let intro = b_str(body, &["intro"]); let domain = b_str(body, &["domain"]); let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_tenant SET company_name=COALESCE($1,company_name), contact_user_name=COALESCE($2,contact_user_name), contact_phone=COALESCE($3,contact_phone), license_number=COALESCE($4,license_number), address=COALESCE($5,address), intro=COALESCE($6,intro), domain=COALESCE($7,domain), remark=COALESCE($8,remark), package_id=CASE WHEN $9::bigint IS NULL THEN package_id WHEN $9::bigint <= 0 THEN NULL ELSE $9::bigint END, expire_time=CASE WHEN $10 IS NULL THEN expire_time ELSE CAST(NULLIF($10,'') AS timestamptz) END, account_count=COALESCE($11,account_count), status=COALESCE($12,status), update_by=$13, update_time=now() WHERE id=$14")
        .bind(&company).bind(&contact).bind(&phone).bind(&license).bind(&address).bind(&intro).bind(&domain).bind(&remark)
        .bind(package_id).bind(&expire).bind(account_count.map(|x| x as i32)).bind(&status).bind(auth.user_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn tenant_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["id"]).ok_or_else(|| bad("id 不能为空"))?;
    if tenant_row(conn, id).await?.is_none() { return Err(not_found()); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("租户状态仅支持 0 正常 / 1 停用")); }
    if id == 1 && status == "1" { return Err(bad("默认租户不允许停用")); }
    sqlx::query("UPDATE sys_tenant SET status=$1, update_by=$2, update_time=now() WHERE id=$3").bind(&status).bind(auth.user_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn tenant_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("租户ID无效")); }
    if list.contains(&1) { return Err(bad("默认租户不允许删除")); }
    for id in &list {
        let Some(t) = tenant_row(conn, *id).await? else { continue; };
        let tid = t.get("tenantId").and_then(Value::as_str).unwrap_or("").replace('\'', "''");
        if count(conn, &format!("SELECT COUNT(*) FROM sys_user WHERE tenant_id='{tid}' AND COALESCE(del_flag,'0')<>'2'"), &[]).await > 0 {
            return Err(bad(&format!("租户下存在用户不允许删除: {tid}")));
        }
    }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("UPDATE sys_tenant SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE id=$2 AND COALESCE(del_flag,'0')<>'2'")
            .bind(auth.user_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

async fn tenant_dynamic(state: &AppState, conn: &mut sqlx::PgConnection, auth: &AuthContext, tid: &str) -> Result<Value, ApiError> {
    let tid = percent_decode(tid);
    let r = util::one(conn, &format!("SELECT row_to_json(t)::text FROM ({} WHERE t.tenant_id=$1 AND COALESCE(t.del_flag,'0')<>'2' LIMIT 1) t", TENANT_SELECT), &[util::opt(&tid)]).await?;
    let Some(x) = r else { return Err(not_found()); };
    let t = tenant_json(&x);
    if t.get("status").and_then(Value::as_str) != Some("0") { return Err(bad("租户已停用")); }
    state.cache.set(&format!("tenant:dynamic:{}", auth.user_id), &tid, 3600);
    Ok(json!({"dynamic": true, "tenant": t}))
}

async fn tenant_dynamic_clear(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    state.cache.del(&format!("tenant:dynamic:{}", auth.user_id));
    Ok(json!({"dynamic": null, "cleared": true}))
}

async fn tenant_sync_package(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let id = qp(query, "tenantId").parse::<i64>().or_else(|_| qp(query, "id").parse::<i64>()).map_err(|_| bad("tenantId 不能为空"))?;
    let pid = qp(query, "packageId").parse::<i64>().map_err(|_| bad("packageId 不能为空"))?;
    let Some(t) = tenant_row(conn, id).await? else { return Err(not_found()); };
    if pid > 0 && !pkg_exists(conn, pid).await? { return Err(bad("租户套餐不存在")); }
    sqlx::query("UPDATE sys_tenant SET package_id=CASE WHEN $1<=0 THEN NULL ELSE $1 END, update_by=$2, update_time=now() WHERE id=$3")
        .bind(pid).bind(auth.user_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
    let pname = if pid > 0 { pkg_row(conn, pid).await?.and_then(|p| p.get("packageName").and_then(Value::as_str).map(String::from)) } else { None };
    Ok(json!({"synced": true, "id": id, "tenantId": t.get("tenantId"), "packageId": pid, "packageName": pname}))
}

async fn tenant_sync_dict(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let tid = { let v = qp(query, "tenantId"); if v.is_empty() { auth.tenant_id.clone() } else { v } };
    if count(conn, "SELECT COUNT(*) FROM sys_tenant WHERE tenant_id=$1 AND COALESCE(del_flag,'0')<>'2'", &[util::opt(&tid)]).await == 0 { return Err(not_found()); }
    let types = count(conn, "SELECT COUNT(*) FROM sys_dict_type WHERE tenant_id=$1", &[util::opt(&tid)]).await;
    let data = count(conn, "SELECT COUNT(*) FROM sys_dict_data WHERE tenant_id=$1", &[util::opt(&tid)]).await;
    Ok(json!({"synced": true, "tenantId": tid, "dictTypes": types, "dictData": data}))
}

async fn tenant_sync_config(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let tid = { let v = qp(query, "tenantId"); if v.is_empty() { auth.tenant_id.clone() } else { v } };
    if count(conn, "SELECT COUNT(*) FROM sys_tenant WHERE tenant_id=$1 AND COALESCE(del_flag,'0')<>'2'", &[util::opt(&tid)]).await == 0 { return Err(not_found()); }
    let configs = count(conn, "SELECT COUNT(*) FROM sys_config WHERE tenant_id=$1", &[util::opt(&tid)]).await;
    Ok(json!({"synced": true, "tenantId": tid, "configs": configs}))
}


// ==================== Day 175 客户端管理 ====================

fn client_json(x: &Value) -> Value {
    json!({
        "id": x.get("id"), "clientId": x.get("client_id"), "clientKey": x.get("client_key"),
        "clientSecret": x.get("client_secret"), "grantType": x.get("grant_type"), "deviceType": x.get("device_type"),
        "activeTimeout": x.get("active_timeout"), "timeout": x.get("timeout"), "status": x.get("status"),
        "appid": x.get("appid"), "appSecret": x.get("app_secret"), "createTime": x.get("create_time")
    })
}

async fn client_row(conn: &mut sqlx::PgConnection, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, client_id, client_key, client_secret, grant_type, device_type, active_timeout, timeout, status, appid, app_secret, create_time FROM sys_client WHERE id=CAST($1 AS bigint) AND COALESCE(del_flag,'0')<>'2' LIMIT 1) t", &[util::opt(id.to_string())]).await?;
    Ok(r.map(|x| client_json(&x)))
}

async fn client_get(conn: &mut sqlx::PgConnection, _auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match client_row(conn, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

fn client_where(query: &str) -> String {
    let mut w = "WHERE COALESCE(del_flag,'0')<>'2'".to_string();
    for (k, col) in [("clientId", "client_id"), ("clientKey", "client_key"), ("grantType", "grant_type"), ("deviceType", "device_type")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    let st = qp(query, "status"); if !st.is_empty() { w.push_str(&format!(" AND status='{}'", st.replace('\'', "''"))); }
    w
}

async fn client_list_rows(conn: &mut sqlx::PgConnection, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = client_where(query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_client {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT id, client_id, client_key, client_secret, grant_type, device_type, active_timeout, timeout, status, appid, app_secret, create_time FROM sys_client {} ORDER BY id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(client_json).collect(), total, p, s))
}

async fn client_list(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = client_list_rows(conn, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn client_export(conn: &mut sqlx::PgConnection, _auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = client_list_rows(conn, &format!("{}&pageSize=1000&pageNum=1", kept.join("&"))).await?;
    Ok(json!({"fileName": "client_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["id","clientId","clientKey","grantType","deviceType","activeTimeout","timeout","status","appid","createTime"]}))
}

fn valid_client_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

async fn client_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let cid = b_str(body, &["clientId", "client_id"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let ckey = b_str(body, &["clientKey", "client_key"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let csec = b_str(body, &["clientSecret", "client_secret"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let grant = b_str(body, &["grantType", "grant_type"]).map(|x| x.trim().to_string()).unwrap_or_default();
    let dev = b_str(body, &["deviceType", "device_type"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if !valid_client_token(&cid) { return Err(bad("clientId 不能为空且仅允许字母、数字、下划线、横线、点（≤100）")); }
    if !valid_client_token(&ckey) { return Err(bad("clientKey 不能为空且仅允许字母、数字、下划线、横线、点（≤100）")); }
    if csec.is_empty() { return Err(bad("clientSecret 不能为空")); }
    if grant.is_empty() { return Err(bad("grantType 不能为空")); }
    if dev.is_empty() { return Err(bad("deviceType 不能为空")); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("客户端状态仅支持 0 正常 / 1 停用")); }
    let active_timeout = b_i64(body, &["activeTimeout", "active_timeout"]).unwrap_or(1800);
    let timeout = b_i64(body, &["timeout"]).unwrap_or(604800);
    if active_timeout <= 0 || timeout <= 0 { return Err(bad("activeTimeout/timeout 必须大于 0")); }
    if count(conn, "SELECT COUNT(*) FROM sys_client WHERE COALESCE(del_flag,'0')<>'2' AND client_id=$1", &[util::opt(&cid)]).await > 0 { return Err(bad("客户端ID已存在")); }
    if count(conn, "SELECT COUNT(*) FROM sys_client WHERE COALESCE(del_flag,'0')<>'2' AND client_key=$1", &[util::opt(&ckey)]).await > 0 { return Err(bad("客户端Key已存在")); }
    let appid = b_str(body, &["appid"]).unwrap_or_default();
    let app_secret = b_str(body, &["appSecret", "app_secret"]).unwrap_or_default();
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id),0)+1 FROM sys_client").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_client(id, client_id, client_key, client_secret, grant_type, device_type, active_timeout, timeout, status, del_flag, appid, app_secret, create_by, create_time, update_by, update_time) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'0',$10,$11,$12,now(),$12,now())")
        .bind(id).bind(&cid).bind(&ckey).bind(&csec).bind(&grant).bind(&dev).bind(active_timeout as i32).bind(timeout as i32).bind(&status).bind(&appid).bind(&app_secret).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"id": id}))
}

async fn client_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["id"]).ok_or_else(|| bad("id 不能为空"))?;
    let Some(cur) = client_row(conn, id).await? else { return Err(not_found()); };
    let cid = b_str(body, &["clientId", "client_id"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let ckey = b_str(body, &["clientKey", "client_key"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(c) = &cid {
        if !valid_client_token(c) { return Err(bad("clientId 格式不正确")); }
        if c != cur.get("clientId").and_then(Value::as_str).unwrap_or("") && count(conn, "SELECT COUNT(*) FROM sys_client WHERE COALESCE(del_flag,'0')<>'2' AND client_id=$1", &[util::opt(c)]).await > 0 { return Err(bad("客户端ID已存在")); }
    }
    if let Some(k) = &ckey {
        if !valid_client_token(k) { return Err(bad("clientKey 格式不正确")); }
        if k != cur.get("clientKey").and_then(Value::as_str).unwrap_or("") && count(conn, "SELECT COUNT(*) FROM sys_client WHERE COALESCE(del_flag,'0')<>'2' AND client_key=$1", &[util::opt(k)]).await > 0 { return Err(bad("客户端Key已存在")); }
    }
    let csec = b_str(body, &["clientSecret", "client_secret"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let grant = b_str(body, &["grantType", "grant_type"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let dev = b_str(body, &["deviceType", "device_type"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let active_timeout = b_i64(body, &["activeTimeout", "active_timeout"]).map(|x| x as i32);
    let timeout = b_i64(body, &["timeout"]).map(|x| x as i32);
    if let Some(v) = active_timeout { if v <= 0 { return Err(bad("activeTimeout 必须大于 0")); } }
    if let Some(v) = timeout { if v <= 0 { return Err(bad("timeout 必须大于 0")); } }
    let status = if body.get("status").is_some() { let s = b_flag(body, &["status"], "0"); if s != "0" && s != "1" { return Err(bad("客户端状态仅支持 0 正常 / 1 停用")); } Some(s) } else { None };
    let appid = b_str(body, &["appid"]); let app_secret = b_str(body, &["appSecret", "app_secret"]);
    sqlx::query("UPDATE sys_client SET client_id=COALESCE($1,client_id), client_key=COALESCE($2,client_key), client_secret=COALESCE($3,client_secret), grant_type=COALESCE($4,grant_type), device_type=COALESCE($5,device_type), active_timeout=COALESCE($6,active_timeout), timeout=COALESCE($7,timeout), status=COALESCE($8,status), appid=COALESCE($9,appid), app_secret=COALESCE($10,app_secret), update_by=$11, update_time=now() WHERE id=$12")
        .bind(&cid).bind(&ckey).bind(&csec).bind(&grant).bind(&dev).bind(active_timeout).bind(timeout).bind(&status).bind(&appid).bind(&app_secret).bind(auth.user_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn client_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["id"]).ok_or_else(|| bad("id 不能为空"))?;
    if client_row(conn, id).await?.is_none() { return Err(not_found()); }
    let status = b_flag(body, &["status"], "0");
    if status != "0" && status != "1" { return Err(bad("客户端状态仅支持 0 正常 / 1 停用")); }
    sqlx::query("UPDATE sys_client SET status=$1, update_by=$2, update_time=now() WHERE id=$3").bind(&status).bind(auth.user_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn client_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("客户端ID无效")); }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("UPDATE sys_client SET del_flag='2', status='1', update_by=$1, update_time=now() WHERE id=$2 AND COALESCE(del_flag,'0')<>'2'")
            .bind(auth.user_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}


// ==================== Day 176 OSS 配置与文件 ====================

fn oss_cfg_json(x: &Value) -> Value {
    json!({
        "ossConfigId": x.get("oss_config_id"), "tenantId": x.get("tenant_id"), "configKey": x.get("config_key"),
        "accessKey": x.get("access_key"), "secretKey": x.get("secret_key"), "bucketName": x.get("bucket_name"),
        "prefix": x.get("prefix"), "endpoint": x.get("endpoint"), "domain": x.get("domain"),
        "isHttps": x.get("is_https"), "region": x.get("region"), "accessPolicy": x.get("access_policy"),
        "status": x.get("status"), "ext1": x.get("ext1"), "remark": x.get("remark"), "createTime": x.get("create_time")
    })
}

async fn oss_cfg_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT oss_config_id, tenant_id, config_key, access_key, secret_key, bucket_name, prefix, endpoint, domain, is_https, region, access_policy, status, ext1, remark, create_time FROM sys_oss_config WHERE tenant_id=$1 AND oss_config_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    Ok(r.map(|x| oss_cfg_json(&x)))
}

async fn oss_cfg_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: &str) -> Result<Value, ApiError> {
    let id: i64 = id.parse().map_err(|_| not_found())?;
    match oss_cfg_row(conn, auth, id).await? { Some(v) => Ok(v), None => Err(not_found()) }
}

fn oss_cfg_where(auth: &AuthContext, query: &str) -> String {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("configKey", "config_key"), ("bucketName", "bucket_name"), ("endpoint", "endpoint")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    for (k, col) in [("status", "status"), ("accessPolicy", "access_policy")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col}='{}'", v.replace('\'', "''"))); }
    }
    w
}

async fn oss_cfg_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = oss_cfg_where(auth, query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_oss_config {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT oss_config_id, tenant_id, config_key, access_key, secret_key, bucket_name, prefix, endpoint, domain, is_https, region, access_policy, status, ext1, remark, create_time FROM sys_oss_config {} ORDER BY oss_config_id LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    let items: Vec<Value> = list.iter().map(oss_cfg_json).collect();
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

fn valid_oss_config_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 50 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

async fn oss_cfg_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let key = b_str(body, &["configKey", "config_key"]).map(|x| x.trim().to_string()).unwrap_or_default();
    if !valid_oss_config_key(&key) { return Err(bad("configKey 不能为空且仅允许字母、数字、下划线、横线（≤50）")); }
    if count(conn, "SELECT COUNT(*) FROM sys_oss_config WHERE tenant_id=$1 AND config_key=$2", &[util::opt(&auth.tenant_id), util::opt(&key)]).await > 0 { return Err(bad("配置键 configKey 已存在")); }
    let is_https = b_flag(body, &["isHttps", "is_https"], "N").to_uppercase();
    if is_https != "Y" && is_https != "N" { return Err(bad("isHttps 仅支持 Y / N")); }
    let access_policy = b_flag(body, &["accessPolicy", "access_policy"], "1");
    if !["0", "1", "2"].contains(&access_policy.as_str()) { return Err(bad("accessPolicy 仅支持 0 / 1 / 2")); }
    let status = b_flag(body, &["status"], "1");
    if status != "0" && status != "1" { return Err(bad("配置状态仅支持 0 正常 / 1 停用")); }
    let g = |keys: &[&str]| b_str(body, keys).unwrap_or_default();
    let access_key = g(&["accessKey", "access_key"]); let secret_key = g(&["secretKey", "secret_key"]);
    let bucket = g(&["bucketName", "bucket_name"]); let prefix = g(&["prefix"]);
    let endpoint = g(&["endpoint"]); let domain = g(&["domain"]); let region = g(&["region"]);
    let ext1 = g(&["ext1"]); let remark = g(&["remark"]);
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(oss_config_id),0)+1 FROM sys_oss_config").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    sqlx::query("INSERT INTO sys_oss_config(oss_config_id, tenant_id, config_key, access_key, secret_key, bucket_name, prefix, endpoint, domain, is_https, region, access_policy, status, ext1, remark, create_by, create_time, update_by, update_time) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,now(),$16,now())")
        .bind(id).bind(&auth.tenant_id).bind(&key).bind(&access_key).bind(&secret_key).bind(&bucket).bind(&prefix).bind(&endpoint).bind(&domain)
        .bind(&is_https).bind(&region).bind(&access_policy).bind(&status).bind(&ext1).bind(&remark).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(json!({"ossConfigId": id}))
}

async fn oss_cfg_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["ossConfigId", "oss_config_id"]).ok_or_else(|| bad("ossConfigId 不能为空"))?;
    let Some(cur) = oss_cfg_row(conn, auth, id).await? else { return Err(not_found()); };
    let key = b_str(body, &["configKey", "config_key"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(k) = &key {
        if !valid_oss_config_key(k) { return Err(bad("configKey 格式不正确")); }
        if k != cur.get("configKey").and_then(Value::as_str).unwrap_or("") && count(conn, "SELECT COUNT(*) FROM sys_oss_config WHERE tenant_id=$1 AND config_key=$2", &[util::opt(&auth.tenant_id), util::opt(k)]).await > 0 { return Err(bad("配置键 configKey 已存在")); }
    }
    let is_https = if body.get("isHttps").is_some() || body.get("is_https").is_some() { let v = b_flag(body, &["isHttps", "is_https"], "N").to_uppercase(); if v != "Y" && v != "N" { return Err(bad("isHttps 仅支持 Y / N")); } Some(v) } else { None };
    let access_policy = if body.get("accessPolicy").is_some() || body.get("access_policy").is_some() { let v = b_flag(body, &["accessPolicy", "access_policy"], "1"); if !["0", "1", "2"].contains(&v.as_str()) { return Err(bad("accessPolicy 仅支持 0 / 1 / 2")); } Some(v) } else { None };
    let status = if body.get("status").is_some() { let v = b_flag(body, &["status"], "1"); if v != "0" && v != "1" { return Err(bad("配置状态仅支持 0 正常 / 1 停用")); } Some(v) } else { None };
    let access_key = b_str(body, &["accessKey", "access_key"]); let secret_key = b_str(body, &["secretKey", "secret_key"]);
    let bucket = b_str(body, &["bucketName", "bucket_name"]); let prefix = b_str(body, &["prefix"]);
    let endpoint = b_str(body, &["endpoint"]); let domain = b_str(body, &["domain"]); let region = b_str(body, &["region"]);
    let ext1 = b_str(body, &["ext1"]); let remark = b_str(body, &["remark"]);
    sqlx::query("UPDATE sys_oss_config SET config_key=COALESCE($1,config_key), access_key=COALESCE($2,access_key), secret_key=COALESCE($3,secret_key), bucket_name=COALESCE($4,bucket_name), prefix=COALESCE($5,prefix), endpoint=COALESCE($6,endpoint), domain=COALESCE($7,domain), is_https=COALESCE($8,is_https), region=COALESCE($9,region), access_policy=COALESCE($10,access_policy), status=COALESCE($11,status), ext1=COALESCE($12,ext1), remark=COALESCE($13,remark), update_by=$14, update_time=now() WHERE tenant_id=$15 AND oss_config_id=$16")
        .bind(&key).bind(&access_key).bind(&secret_key).bind(&bucket).bind(&prefix).bind(&endpoint).bind(&domain).bind(&is_https).bind(&region)
        .bind(&access_policy).bind(&status).bind(&ext1).bind(&remark).bind(auth.user_id).bind(&auth.tenant_id).bind(id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn oss_cfg_change_status(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = b_i64(body, &["ossConfigId", "oss_config_id"]).ok_or_else(|| bad("ossConfigId 不能为空"))?;
    let Some(cur) = oss_cfg_row(conn, auth, id).await? else { return Err(not_found()); };
    let status = b_flag(body, &["status"], "1");
    if status != "0" && status != "1" { return Err(bad("配置状态仅支持 0 正常 / 1 停用")); }
    if cur.get("configKey").and_then(Value::as_str) == Some("master") && status == "1" { return Err(bad("主配置 master 不允许停用")); }
    sqlx::query("UPDATE sys_oss_config SET status=$1, update_by=$2, update_time=now() WHERE tenant_id=$3 AND oss_config_id=$4")
        .bind(&status).bind(auth.user_id).bind(&auth.tenant_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
    Ok(Value::Null)
}

async fn oss_cfg_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("OSS配置ID无效")); }
    for id in &list {
        if let Some(c) = oss_cfg_row(conn, auth, *id).await? {
            if c.get("configKey").and_then(Value::as_str) == Some("master") { return Err(bad("主配置 master 不允许删除")); }
        }
    }
    let mut deleted = 0i64;
    for id in &list {
        let n = sqlx::query("DELETE FROM sys_oss_config WHERE tenant_id=$1 AND oss_config_id=$2").bind(&auth.tenant_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
        deleted += n as i64;
    }
    Ok(json!({"deleted": deleted}))
}

fn oss_meta(x: &Value) -> (String, String, i64, String) {
    let raw = x.get("ext1").and_then(Value::as_str).unwrap_or("");
    let meta: Value = serde_json::from_str(raw).unwrap_or(json!({}));
    (
        meta.get("storage").and_then(Value::as_str).unwrap_or("local").to_string(),
        meta.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
        meta.get("size").and_then(Value::as_i64).or_else(|| meta.get("size").and_then(Value::as_str).and_then(|s| s.parse().ok())).unwrap_or(0),
        meta.get("contentType").and_then(Value::as_str).unwrap_or("application/octet-stream").to_string(),
    )
}

fn oss_json(x: &Value) -> Value {
    let (storage, path, size, content_type) = oss_meta(x);
    json!({
        "ossId": x.get("oss_id"), "fileName": x.get("file_name"), "originalName": x.get("original_name"),
        "fileSuffix": x.get("file_suffix"), "url": x.get("url"), "service": x.get("service"),
        "createTime": x.get("create_time"), "size": size, "contentType": content_type,
        "storage": storage, "path": path
    })
}

async fn oss_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Option<Value>, ApiError> {
    let r = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT oss_id, tenant_id, file_name, original_name, file_suffix, url, ext1, create_time, service FROM sys_oss WHERE tenant_id=$1 AND oss_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(id.to_string())]).await?;
    Ok(r)
}

fn oss_where(auth: &AuthContext, query: &str) -> String {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("fileName", "file_name"), ("originalName", "original_name"), ("fileSuffix", "file_suffix"), ("service", "service")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    w
}

async fn oss_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, s) = page(query); let offset = (p - 1) * s;
    let w = oss_where(auth, query);
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_oss {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT oss_id, tenant_id, file_name, original_name, file_suffix, url, ext1, create_time, service FROM sys_oss {} ORDER BY oss_id DESC LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(oss_json).collect(), total, p, s))
}

async fn oss_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = oss_list_rows(conn, auth, query).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn oss_list_by_ids(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("ossId 无效")); }
    let in_list = list.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    let rows_v = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT oss_id, tenant_id, file_name, original_name, file_suffix, url, ext1, create_time, service FROM sys_oss WHERE tenant_id='{}' AND oss_id IN ({}) ORDER BY oss_id DESC) t", auth.tenant_id.replace('\'', "''"), in_list), &[]).await?;
    Ok(Value::Array(rows_v.iter().map(oss_json).collect()))
}

fn sanitize_oss_file_name(name: &str) -> Option<String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 120 { return None; }
    if n.contains('/') || n.contains('\\') || n.contains("..") { return None; }
    if !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') { return None; }
    Some(n.to_string())
}

fn oss_local_root() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("HEDE_ERP_OSS_LOCAL_DIR").unwrap_or_else(|_| "./uploads/oss".to_string()))
}

async fn oss_upload(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    use base64::Engine;
    let raw_b64 = b_str(body, &["contentBase64", "content_base64", "base64", "content"]).unwrap_or_default();
    if raw_b64.trim().is_empty() { return Err(bad("contentBase64 不能为空")); }
    let b64 = if let Some(idx) = raw_b64.find("base64,") { &raw_b64[idx + 7..] } else { raw_b64.as_str() };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| bad("contentBase64 不是合法的 Base64"))?;
    if bytes.is_empty() { return Err(bad("上传内容不能为空")); }
    if bytes.len() > 8 * 1024 * 1024 { return Err(bad("文件大小超过 8MB 限制")); }
    let id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(oss_id),0)+1 FROM sys_oss").fetch_one(&mut *conn).await.map_err(ApiError::from)?;
    let orig = b_str(body, &["originalName", "original_name"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| format!("p176_file_{id}.bin"));
    let fname = match b_str(body, &["fileName", "file_name"]).and_then(|x| sanitize_oss_file_name(&x)) {
        Some(n) => n,
        None => format!("oss_{}.bin", id),
    };
    let suffix = b_str(body, &["fileSuffix", "file_suffix"]).map(|x| x.trim().trim_start_matches('.').to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| {
        orig.rsplit('.').next().filter(|s| *s != orig && !s.is_empty()).unwrap_or("bin").to_string()
    });
    let content_type = b_str(body, &["contentType", "content_type"]).unwrap_or_else(|| "application/octet-stream".to_string());
    let storage = crate::minio::storage_mode().to_string();
    let key = format!("{}/{}", auth.tenant_id, fname);
    let path: String;
    if storage == "minio" {
        crate::minio::put_object(&key, &bytes).await.map_err(|e| bad(&format!("对象存储写入失败: {e}")))?;
        path = key.clone();
    } else {
        let mut dir = oss_local_root();
        if dir.is_relative() {
            if let Ok(cwd) = std::env::current_dir() { dir = cwd.join(dir); }
        }
        dir = dir.join(&auth.tenant_id);
        std::fs::create_dir_all(&dir).map_err(|e| bad(&format!("创建上传目录失败: {e}")))?;
        let p = dir.join(&fname);
        std::fs::write(&p, &bytes).map_err(|e| bad(&format!("写入文件失败: {e}")))?;
        path = std::fs::canonicalize(&p).unwrap_or(p).to_string_lossy().to_string();
    }
    let url = b_str(body, &["url"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| format!("/upload/oss/{}/{}", auth.tenant_id, fname));
    let service = b_str(body, &["service"]).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| storage.clone());
    let meta = json!({"storage": storage, "path": path, "size": bytes.len(), "contentType": content_type, "key": key}).to_string();
    sqlx::query("INSERT INTO sys_oss(oss_id, tenant_id, file_name, original_name, file_suffix, url, ext1, service, create_by, create_time) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,now())")
        .bind(id).bind(&auth.tenant_id).bind(&fname).bind(&orig).bind(&suffix).bind(&url).bind(&meta).bind(&service).bind(auth.user_id)
        .execute(&mut *conn).await.map_err(ApiError::from)?;
    let row = oss_row(conn, auth, id).await?.ok_or_else(not_found)?;
    let mut v = oss_json(&row);
    v["url"] = json!(url);
    Ok(v)
}

async fn oss_download(conn: &mut sqlx::PgConnection, auth: &AuthContext, id_s: &str) -> Result<Value, ApiError> {
    use base64::Engine;
    let id: i64 = id_s.parse().map_err(|_| not_found())?;
    let Some(row) = oss_row(conn, auth, id).await? else { return Err(not_found()); };
    let (storage, _, size, content_type) = oss_meta(&row);
    let meta: Value = serde_json::from_str(row.get("ext1").and_then(Value::as_str).unwrap_or("")).unwrap_or(json!({}));
    let bytes = if storage == "minio" {
        let key = meta.get("key").and_then(Value::as_str).or_else(|| meta.get("path").and_then(Value::as_str)).unwrap_or("").to_string();
        crate::minio::get_object(&key).await.map_err(|_| not_found())?
    } else {
        let path = meta.get("path").and_then(Value::as_str).unwrap_or("").to_string();
        std::fs::read(&path).map_err(|_| not_found())?
    };
    let mut v = oss_json(&row);
    v["size"] = json!(bytes.len());
    v["contentType"] = json!(content_type);
    v["downloadUrl"] = json!(format!("/api/v1/resource/oss/download/{}", id));
    v["base64"] = json!(base64::engine::general_purpose::STANDARD.encode(&bytes));
    let _ = size;
    Ok(v)
}

async fn oss_delete(conn: &mut sqlx::PgConnection, auth: &AuthContext, ids: &str) -> Result<Value, ApiError> {
    let list: Vec<i64> = ids.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if list.is_empty() { return Err(bad("ossId 无效")); }
    let mut deleted = 0i64;
    for id in &list {
        if let Some(row) = oss_row(conn, auth, *id).await? {
            let (storage, path, _, _) = oss_meta(&row);
            if storage != "minio" && !path.is_empty() { let _ = std::fs::remove_file(&path); }
            let n = sqlx::query("DELETE FROM sys_oss WHERE tenant_id=$1 AND oss_id=$2").bind(&auth.tenant_id).bind(*id).execute(&mut *conn).await.map_err(ApiError::from)?.rows_affected();
            deleted += n as i64;
        }
    }
    Ok(json!({"deleted": deleted}))
}


// ==================== Day 177 系统监控（在线用户 / 操作日志 / 登录日志） ====================

fn percent_encode_value(v: &str) -> String {
    let mut out = String::new();
    for b in v.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn body_query_val(body: &Value, key: &str) -> String {
    match body.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => if *b { "true".to_string() } else { "false".to_string() },
        _ => String::new(),
    }
}

fn merge_query_from_body(query: &str, body: &Value, keys: &[&str]) -> String {
    let mut out = query.to_string();
    for k in keys {
        if qp(&out, k).is_empty() {
            let v = body_query_val(body, k);
            if !v.is_empty() {
                out.push('&');
                out.push_str(k);
                out.push('=');
                out.push_str(&percent_encode_value(&v));
            }
        }
    }
    out
}

fn append_date_filter(w: &mut String, col: &str, query: &str, keys: &[&str], end: bool) -> Result<(), ApiError> {
    for k in keys {
        let raw = qp(query, k);
        let v = raw.trim();
        if v.is_empty() { continue; }
        if !v.chars().all(|c| c.is_ascii_digit() || c == '-' || c == ':' || c == ' ' || c == 'T') {
            return Err(bad("时间格式不正确，应为 YYYY-MM-DD 或 YYYY-MM-DD HH:MM:SS"));
        }
        let mut ts = v.replace('T', " ");
        if ts.len() == 10 && ts.chars().filter(|c| *c == '-').count() == 2 {
            ts.push_str(if end { " 23:59:59" } else { " 00:00:00" });
        }
        let op = if end { "<=" } else { ">=" };
        w.push_str(&format!(" AND {col} {op} '{ts}'::timestamp"));
        break;
    }
    Ok(())
}

fn monitor_online_list(state: &AppState, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = {
        let mut v = qp(query, "userName");
        if v.is_empty() { v = qp(query, "user_name"); }
        if v.is_empty() { v = qp(query, "ipaddr"); }
        if v.is_empty() { v = qp(query, "keyword"); }
        v.to_lowercase()
    };
    let (p, s) = page(query);
    let mut sessions: Vec<Value> = state
        .cache
        .list_sessions()
        .into_iter()
        .filter(|item| item.tenant_id == auth.tenant_id)
        .filter(|item| kw.is_empty()
            || item.username.to_lowercase().contains(&kw)
            || item.ip.to_lowercase().contains(&kw)
            || item.jti.to_lowercase().contains(&kw))
        .map(|item| json!({
            "tokenId": item.jti,
            "userId": item.user_id,
            "userName": item.username,
            "tenantId": item.tenant_id,
            "deptName": "",
            "ipaddr": item.ip,
            "loginLocation": "",
            "browser": "",
            "os": "",
            "loginTime": item.login_time,
            "lastAccessTime": item.last_seen,
            "expireTime": chrono::DateTime::from_timestamp(item.exp, 0).map(|v| v.to_rfc3339()).unwrap_or_default()
        }))
        .collect();
    let total = sessions.len() as i64;
    let offset = ((p - 1) * s) as usize;
    sessions = sessions.into_iter().skip(offset).take(s as usize).collect();
    Ok(json!({"items": sessions, "total": total, "pageNum": p, "pageSize": s}))
}

fn monitor_online_kick(state: &AppState, auth: &AuthContext, token_id: &str) -> Result<Value, ApiError> {
    let token_id = percent_decode(token_id);
    if token_id.is_empty() { return Err(not_found()); }
    let Some(session) = state.cache.list_sessions().into_iter().find(|item| item.jti == token_id && item.tenant_id == auth.tenant_id) else {
        return Err(not_found());
    };
    state.cache.remove_session(&token_id);
    let ttl = (session.exp - chrono::Utc::now().timestamp()).max(1) as u64;
    state.cache.revoke(&token_id, ttl);
    Ok(json!({"deleted": 1, "tokenId": token_id}))
}

fn operlog_json(x: &Value) -> Value {
    json!({
        "operId": x.get("oper_id"), "tenantId": x.get("tenant_id"), "title": x.get("title"),
        "businessType": x.get("business_type"), "method": x.get("method"), "requestMethod": x.get("request_method"),
        "operatorType": x.get("operator_type"), "operName": x.get("oper_name"), "deptName": x.get("dept_name"),
        "operUrl": x.get("oper_url"), "operIp": x.get("oper_ip"), "operLocation": x.get("oper_location"),
        "operParam": x.get("oper_param"), "jsonResult": x.get("json_result"), "status": x.get("status"),
        "errorMsg": x.get("error_msg"), "operTime": x.get("oper_time"), "costTime": x.get("cost_time")
    })
}

fn operlog_where(auth: &AuthContext, query: &str) -> Result<String, ApiError> {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("title", "title"), ("operName", "oper_name"), ("oper_name", "oper_name"), ("operIp", "oper_ip"), ("oper_ip", "oper_ip"), ("operLocation", "oper_location")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    for (k, col) in [("businessType", "business_type"), ("business_type", "business_type"), ("operatorType", "operator_type"), ("status", "status")] {
        let v = qp(query, k);
        if !v.is_empty() {
            if let Ok(n) = v.trim().parse::<i64>() {
                w.push_str(&format!(" AND {col}={n}"));
            } else {
                return Err(bad("businessType/operatorType/status 必须为整数"));
            }
        }
    }
    append_date_filter(&mut w, "oper_time", query, &["beginTime", "begin_time", "params[beginTime]"], false)?;
    append_date_filter(&mut w, "oper_time", query, &["endTime", "end_time", "params[endTime]"], true)?;
    Ok(w)
}

async fn operlog_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str, limit_cap: i64) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (mut p, mut s) = page(query);
    if s > limit_cap { s = limit_cap; }
    if p < 1 { p = 1; }
    let offset = (p - 1) * s;
    let w = operlog_where(auth, query)?;
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_oper_log {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT oper_id, tenant_id, title, business_type, method, request_method, operator_type, oper_name, dept_name, oper_url, oper_ip, oper_location, oper_param, json_result, status, error_msg, oper_time, cost_time FROM sys_oper_log {} ORDER BY oper_id DESC LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(operlog_json).collect(), total, p, s))
}

async fn operlog_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = operlog_list_rows(conn, auth, query, 500).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn operlog_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str, body: &Value) -> Result<Value, ApiError> {
    let keys = ["title", "operName", "operIp", "businessType", "operatorType", "status", "beginTime", "endTime"];
    let q = merge_query_from_body(query, body, &keys);
    let kept: Vec<&str> = q.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = operlog_list_rows(conn, auth, &format!("{}&pageSize=2000&pageNum=1", kept.join("&")), 2000).await?;
    Ok(json!({"fileName": "operlog_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["operId","title","businessType","operName","operIp","operLocation","requestMethod","operUrl","status","costTime","operTime"]}))
}

fn logininfor_json(x: &Value) -> Value {
    json!({
        "infoId": x.get("info_id"), "tenantId": x.get("tenant_id"), "userName": x.get("user_name"),
        "clientKey": x.get("client_key"), "deviceType": x.get("device_type"), "ipaddr": x.get("ipaddr"),
        "loginLocation": x.get("login_location"), "browser": x.get("browser"), "os": x.get("os"),
        "status": x.get("status"), "msg": x.get("msg"), "loginTime": x.get("login_time")
    })
}

fn logininfor_where(auth: &AuthContext, query: &str) -> Result<String, ApiError> {
    let mut w = format!("WHERE tenant_id='{}'", auth.tenant_id.replace('\'', "''"));
    for (k, col) in [("userName", "user_name"), ("user_name", "user_name"), ("ipaddr", "ipaddr"), ("msg", "msg"), ("loginLocation", "login_location")] {
        let v = qp(query, k);
        if !v.is_empty() { w.push_str(&format!(" AND {col} ILIKE '%{}%'", v.replace('\'', "''"))); }
    }
    let st = qp(query, "status");
    if !st.is_empty() {
        if st != "0" && st != "1" { return Err(bad("登录状态仅支持 0 成功 / 1 失败")); }
        w.push_str(&format!(" AND status='{st}'"));
    }
    append_date_filter(&mut w, "login_time", query, &["beginTime", "begin_time", "params[beginTime]"], false)?;
    append_date_filter(&mut w, "login_time", query, &["endTime", "end_time", "params[endTime]"], true)?;
    Ok(w)
}

async fn logininfor_list_rows(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str, limit_cap: i64) -> Result<(Vec<Value>, i64, i64, i64), ApiError> {
    let (p, mut s) = page(query);
    if s > limit_cap { s = limit_cap; }
    let offset = (p - 1) * s;
    let w = logininfor_where(auth, query)?;
    let total = count(conn, &format!("SELECT COUNT(*) FROM sys_logininfor {}", w), &[]).await;
    let list = rows(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT info_id, tenant_id, user_name, client_key, device_type, ipaddr, login_location, browser, os, status, msg, login_time FROM sys_logininfor {} ORDER BY info_id DESC LIMIT {s} OFFSET {offset}) t", w), &[]).await?;
    Ok((list.iter().map(logininfor_json).collect(), total, p, s))
}

async fn logininfor_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let (items, total, p, s) = logininfor_list_rows(conn, auth, query, 500).await?;
    Ok(json!({"items": items, "total": total, "pageNum": p, "pageSize": s}))
}

async fn logininfor_export(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str, body: &Value) -> Result<Value, ApiError> {
    let keys = ["userName", "ipaddr", "status", "beginTime", "endTime", "msg"];
    let q = merge_query_from_body(query, body, &keys);
    let kept: Vec<&str> = q.split('&').filter(|p| !p.starts_with("pageNum=") && !p.starts_with("pageSize=") && !p.is_empty()).collect();
    let (items, _t, _, _) = logininfor_list_rows(conn, auth, &format!("{}&pageSize=2000&pageNum=1", kept.join("&")), 2000).await?;
    Ok(json!({"fileName": "logininfor_export.json", "contentType": "application/json", "total": items.len(), "rows": items, "columns": ["infoId","userName","ipaddr","loginLocation","browser","os","status","msg","loginTime"]}))
}


// ==================== Day 178 社交绑定（当前用户第三方账号绑定） ====================

fn social_json(x: &Value) -> Value {
    json!({
        "id": x.get("id"), "userId": x.get("user_id"), "tenantId": x.get("tenant_id"),
        "authId": x.get("auth_id"), "source": x.get("source"), "accessToken": x.get("access_token"),
        "expireIn": x.get("expire_in"), "refreshToken": x.get("refresh_token"),
        "openId": x.get("open_id"), "userName": x.get("user_name"), "nickName": x.get("nick_name"),
        "email": x.get("email"), "avatar": x.get("avatar"), "accessCode": x.get("access_code"),
        "unionId": x.get("union_id"), "scope": x.get("scope"), "tokenType": x.get("token_type"),
        "idToken": x.get("id_token"), "macAlgorithm": x.get("mac_algorithm"), "macKey": x.get("mac_key"),
        "code": x.get("code"), "oauthToken": x.get("oauth_token"), "oauthTokenSecret": x.get("oauth_token_secret"),
        "createTime": x.get("create_time")
    })
}

async fn social_list(conn: &mut sqlx::PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    let list = rows(conn, "SELECT row_to_json(t)::text FROM (SELECT id, user_id, tenant_id, auth_id, source, access_token, expire_in, refresh_token, open_id, user_name, nick_name, email, avatar, access_code, union_id, scope, token_type, id_token, mac_algorithm, mac_key, code, oauth_token, oauth_token_secret, create_time FROM sys_social WHERE tenant_id=$1 AND user_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY id) t",
        &[util::opt(&auth.tenant_id), util::opt(auth.user_id.to_string())]).await?;
    Ok(Value::Array(list.iter().map(social_json).collect()))
}


// ==================== Day 179 运行时只读观测（runtime attestation） ====================

fn sha256_hex(input: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let out = hasher.finalize();
    let mut s = String::with_capacity(out.len() * 2);
    for b in out.iter() { s.push_str(&format!("{:02x}", b)); }
    s
}

struct RuntimeInstance {
    started_at: String,
    instance_sha256: String,
}

static RUNTIME_INSTANCE: OnceLock<RuntimeInstance> = OnceLock::new();

fn runtime_instance() -> &'static RuntimeInstance {
    RUNTIME_INSTANCE.get_or_init(|| {
        let pid = std::process::id();
        let started_at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
        let nonce = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let random_digest = sha256_hex(&nonce);
        let instance_sha256 = sha256_hex(&format!("{}:{}:{}", pid, started_at, random_digest));
        RuntimeInstance { started_at, instance_sha256 }
    })
}

fn attest_profiles() -> Vec<String> {
    for key in ["HEDE_ERP_PROFILE", "APP_ENV"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim();
            if !v.is_empty() {
                return v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
            }
        }
    }
    vec!["dev".to_string()]
}

struct AttestDatasource {
    status: &'static str,
    category: Option<&'static str>,
    identities: Value,
}

async fn attest_datasource(state: &AppState) -> AttestDatasource {
    let failed = |cat: &'static str| AttestDatasource { status: "UNPROVEN", category: Some(cat), identities: json!({}) };
    let mut tx = match state.pool.begin().await { Ok(t) => t, Err(_) => return failed("ATTESTATION_DATASOURCE_READ_FAILED") };
    if sqlx::query("SET TRANSACTION READ ONLY").execute(&mut *tx).await.is_err() {
        return failed("ATTESTATION_DATASOURCE_READ_FAILED");
    }
    let row = sqlx::query("SELECT current_database() AS db, inet_server_port() AS port, system_identifier::text AS sysid FROM pg_control_system()")
        .fetch_optional(&mut *tx)
        .await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return failed("ATTESTATION_DATASOURCE_TARGET_UNPROVEN"),
        Err(_) => return failed("ATTESTATION_DATASOURCE_READ_FAILED"),
    };
    let db: Option<String> = row.try_get("db").ok();
    let port: Option<i32> = row.try_get("port").ok().flatten();
    let sysid: Option<String> = row.try_get("sysid").ok().flatten();
    let expected_db = std::env::var("HEDE_ERP_ATTEST_SCHEMA").unwrap_or_else(|_| "hede_ERP".to_string());
    let expected_port: i32 = std::env::var("HEDE_ERP_ATTEST_PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(5432);
    let valid_sysid = sysid.as_deref().map(|v| { let n = v.len(); n >= 10 && n <= 25 && v.chars().all(|c| c.is_ascii_digit()) }).unwrap_or(false);
    if db.as_deref() != Some(expected_db.as_str()) || port != Some(expected_port) || !valid_sysid {
        return failed("ATTESTATION_DATASOURCE_TARGET_UNPROVEN");
    }
    let observed_at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
    let identity = json!({
        "port": port,
        "schema": db,
        "serverUuidSha256": sha256_hex(sysid.as_deref().unwrap_or("")),
        "identitySource": "LIVE_SQL_METADATA_SELECT",
        "observedAt": observed_at
    });
    AttestDatasource { status: "OBSERVED", category: None, identities: json!({ "master": identity }) }
}

async fn runtime_attestation(state: &AppState, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let challenge = {
        let parts: Vec<&str> = query.split('&').filter(|s| !s.is_empty()).collect();
        if parts.len() != 1 { return Err(bad("ATTESTATION_CHALLENGE_INVALID")); }
        let Some((k, v)) = parts[0].split_once('=') else { return Err(bad("ATTESTATION_CHALLENGE_INVALID")); };
        if percent_decode(k) != "challenge" { return Err(bad("ATTESTATION_CHALLENGE_INVALID")); }
        let val = percent_decode(&v.replace('+', " "));
        if val.len() != 64 || !val.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
            return Err(bad("ATTESTATION_CHALLENGE_INVALID"));
        }
        val
    };
    if !auth.has_perm("system:runtime:attest") {
        return Err(crate::error::ApiError(hede_ERP_common::AppError::Forbidden("ATTESTATION_PERMISSION_DENIED".into())));
    }
    let challenge_hash = sha256_hex(&challenge);
    let principal_hash = sha256_hex(&auth.user_id.to_string());
    let tenant_hash = sha256_hex(&auth.tenant_id);
    let profiles = attest_profiles();
    let inst = runtime_instance();
    let pid = std::process::id();
    let observed_at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
    let server_nonce = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let server_nonce_hash = sha256_hex(&server_nonce);

    let profile_ok = profiles.len() == 1 && profiles[0] == "dev";
    let (status, category, ds) = if !profile_ok {
        ("BLOCKED", "ATTESTATION_PROFILE_UNSUPPORTED", AttestDatasource { status: "UNPROVEN", category: Some("ATTESTATION_PROFILE_UNSUPPORTED"), identities: json!({}) })
    } else {
        let ds = attest_datasource(state).await;
        match ds.category {
            Some(cat) => ("BLOCKED", cat, ds),
            None => ("OBSERVED", "LOCAL_RUNTIME_OBSERVED", ds),
        }
    };
    Ok(json!({
        "schemaVersion": 3,
        "status": status,
        "diagnosticCategory": category,
        "businessWriteAuthorized": false,
        "observedAt": observed_at,
        "challengeSha256": challenge_hash,
        "serverNonceSha256": server_nonce_hash,
        "principalSha256": principal_hash,
        "tenantSha256": tenant_hash,
        "runtime": {
            "pid": pid,
            "startedAt": inst.started_at,
            "instanceSha256": inst.instance_sha256,
            "activeProfiles": profiles
        },
        "datasourceObservationStatus": ds.status,
        "datasources": ds.identities
    }))
}
