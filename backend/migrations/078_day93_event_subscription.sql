-- Day 93：事件队列真实业务订阅分发（订阅定义 + 投递回执）
CREATE TABLE IF NOT EXISTS ext_event_subscription (
    subscription_id BIGINT PRIMARY KEY,
    tenant_id VARCHAR(20) NOT NULL DEFAULT '000000',
    name VARCHAR(100) NOT NULL,
    topic VARCHAR(64) NOT NULL,
    tag VARCHAR(64),
    handler VARCHAR(64) NOT NULL DEFAULT 'AUDIT',
    enabled BOOLEAN NOT NULL DEFAULT true,
    create_time TIMESTAMPTZ DEFAULT now(),
    update_time TIMESTAMPTZ DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_ext_event_subscription_tenant
    ON ext_event_subscription (tenant_id, enabled);

CREATE TABLE IF NOT EXISTS ext_event_delivery (
    delivery_id BIGINT PRIMARY KEY,
    tenant_id VARCHAR(20) NOT NULL DEFAULT '000000',
    message_id BIGINT NOT NULL,
    subscription_id BIGINT NOT NULL,
    handler VARCHAR(64) NOT NULL,
    status VARCHAR(16) NOT NULL,
    result TEXT,
    error TEXT,
    create_time TIMESTAMPTZ DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_ext_event_delivery_message
    ON ext_event_delivery (tenant_id, message_id);
CREATE INDEX IF NOT EXISTS idx_ext_event_delivery_subscription
    ON ext_event_delivery (tenant_id, subscription_id);

-- NOTICE 处理器写入事件通知（EVENT），放宽原 CHAR(1) 类型限制，兼容原有 '1'/'2' 公告类型。
ALTER TABLE sys_notice ALTER COLUMN notice_type TYPE VARCHAR(16);
