-- Day 100：事件 handler 插件化 + HTTP_WEBHOOK
-- 1) 订阅级配置（如 HTTP_WEBHOOK 的 {"url": "...", "headers": {...}, "timeoutSec": 5}）
ALTER TABLE ext_event_subscription ADD COLUMN IF NOT EXISTS config_json text;

-- 2) 可插拔 handler 注册表：handler_code 可在订阅 handler 字段直接引用
CREATE TABLE IF NOT EXISTS ext_event_handler_plugin (
    plugin_id bigserial PRIMARY KEY,
    tenant_id varchar(20) NOT NULL,
    handler_code varchar(64) NOT NULL,
    handler_type varchar(32) NOT NULL,
    config_json text,
    enabled boolean NOT NULL DEFAULT true,
    remark varchar(255),
    create_time timestamptz NOT NULL DEFAULT now(),
    update_time timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, handler_code)
);
