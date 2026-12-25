//! 生产部署安全配置校验：启动时 fail-closed，拒绝默认密钥/宽松 CORS/调试开关/演示账号。
//! 仅当 `HEDE_ERP_ENV` / `APP_ENV` / `HEDE_ERP_PROFILE` 任一为 production/prod 时生效。

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string())
}

pub fn is_production() -> bool {
    ["HEDE_ERP_ENV", "APP_ENV", "HEDE_ERP_PROFILE"].iter().any(|key| {
        env_value(key)
            .map(|value| value.eq_ignore_ascii_case("production") || value.eq_ignore_ascii_case("prod"))
            .unwrap_or(false)
    })
}

pub fn env_flag(name: &str) -> bool {
    env_value(name)
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .unwrap_or(false)
}

/// 返回所有未通过的生产安全配置项；非生产环境始终返回 Ok。
pub fn validate_production_config() -> Result<(), Vec<String>> {
    if !is_production() {
        return Ok(());
    }
    let mut issues: Vec<String> = Vec::new();

    let jwt = env_value("HEDE_ERP_JWT_SECRET").unwrap_or_default();
    let jwt_lower = jwt.to_ascii_lowercase();
    if jwt.len() < 32
        || jwt_lower.contains("dev-secret")
        || jwt_lower.contains("change-me")
        || jwt_lower.contains("changeme")
        || jwt_lower == "secret"
    {
        issues.push("HEDE_ERP_JWT_SECRET 必须设置为至少 32 字符的随机密钥，且不得包含 dev-secret/change-me 等默认值".into());
    }

    let cors = env_value("HEDE_ERP_CORS_ORIGINS").unwrap_or_default();
    if cors.is_empty() {
        issues.push("HEDE_ERP_CORS_ORIGINS 必须设置为逗号分隔的 HTTPS 来源白名单（禁止留空使用宽松 CORS）".into());
    } else {
        let origins: Vec<&str> = cors.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if origins.is_empty() {
            issues.push("HEDE_ERP_CORS_ORIGINS 不能为空".into());
        }
        for origin in origins {
            if origin == "*" || origin.contains('*') {
                issues.push(format!("HEDE_ERP_CORS_ORIGINS 不允许通配符来源：{origin}"));
            } else if !(origin.starts_with("https://") || origin.starts_with("http://")) || origin.ends_with('/') {
                issues.push(format!("HEDE_ERP_CORS_ORIGINS 来源格式非法（需为 https://host[:port] 且不带路径/末尾斜杠）：{origin}"));
            }
        }
    }

    if env_flag("HEDE_ERP_CAPTCHA_DEBUG") {
        issues.push("生产环境禁止 HEDE_ERP_CAPTCHA_DEBUG=true".into());
    }
    if env_flag("HEDE_ERP_WEBHOOK_ALLOW_PRIVATE") {
        issues.push("生产环境禁止 HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true（会放开 Webhook 私网 SSRF 防护）".into());
    }
    if !env_flag("HEDE_ERP_DISABLE_DEMO_ACCOUNTS") {
        issues.push("生产环境必须设置 HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true 以禁用演示账号默认口令".into());
    }
    let redis = env_value("HEDE_ERP_REDIS_URL").unwrap_or_default();
    if !(redis.starts_with("redis://") || redis.starts_with("rediss://")) {
        issues.push("HEDE_ERP_REDIS_URL 必须设置为 redis:// 或 rediss:// 地址（生产禁用内存缓存/会话）".into());
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}
