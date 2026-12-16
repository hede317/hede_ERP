-- 004: 对接层表：Webhook、IoT 遥测、知识库、MCP 工具注册。

CREATE TABLE IF NOT EXISTS int_webhook_subscription (
    id          BIGSERIAL PRIMARY KEY,
    name        TEXT NOT NULL,
    target_url  TEXT NOT NULL,
    event_types TEXT[] NOT NULL DEFAULT '{}',
    enabled     BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS int_webhook_delivery (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES int_webhook_subscription(id) ON DELETE CASCADE,
    event_type      TEXT NOT NULL,
    payload         JSONB NOT NULL,
    status          TEXT NOT NULL DEFAULT 'PENDING',
    attempts        INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    delivered_at    TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_int_webhook_delivery_status ON int_webhook_delivery (status, id);
CREATE INDEX IF NOT EXISTS idx_int_webhook_delivery_subscription ON int_webhook_delivery (subscription_id);

CREATE TABLE IF NOT EXISTS int_iot_telemetry (
    id          BIGSERIAL PRIMARY KEY,
    tenant_id   VARCHAR(20) NOT NULL DEFAULT '000000',
    device_code TEXT NOT NULL,
    metric      TEXT NOT NULL DEFAULT 'value',
    value       NUMERIC,
    payload     JSONB,
    source      TEXT NOT NULL DEFAULT 'HTTP',
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_int_iot_telemetry_device_time ON int_iot_telemetry (device_code, received_at DESC);

CREATE TABLE IF NOT EXISTS int_knowledge_document (
    id         BIGSERIAL PRIMARY KEY,
    tenant_id  VARCHAR(20) NOT NULL DEFAULT '000000',
    title      TEXT NOT NULL,
    content    TEXT NOT NULL,
    source_uri TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_int_knowledge_document_title ON int_knowledge_document (title);

CREATE TABLE IF NOT EXISTS int_mcp_tool (
    id           BIGSERIAL PRIMARY KEY,
    name         TEXT NOT NULL UNIQUE,
    description  TEXT,
    endpoint     TEXT,
    input_schema JSONB,
    enabled      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO int_mcp_tool (name, description, endpoint, input_schema) VALUES
  ('erp.material.list', '按关键字分页查询物料主数据', '/api/v1/erp/bd/material/list',
   '{"type":"object","properties":{"keyword":{"type":"string"},"page":{"type":"integer"},"pageSize":{"type":"integer"}}}'::jsonb),
  ('erp.sales_order.list', '按关键字或状态分页查询销售订单', '/api/v1/erp/so/orderheader/list',
   '{"type":"object","properties":{"keyword":{"type":"string"},"status":{"type":"string"},"page":{"type":"integer"},"pageSize":{"type":"integer"}}}'::jsonb),
  ('iot.telemetry.ingest', '写入一条设备遥测数据', '/api/v1/integration/iot/telemetry',
   '{"type":"object","required":["deviceCode"],"properties":{"deviceCode":{"type":"string"},"metric":{"type":"string"},"value":{"type":"number"},"payload":{"type":"object"}}}'::jsonb),
  ('ai.knowledge.search', '按关键字检索企业知识库', '/api/v1/integration/ai/knowledge/search',
   '{"type":"object","required":["q"],"properties":{"q":{"type":"string"},"limit":{"type":"integer"}}}'::jsonb)
ON CONFLICT (name) DO NOTHING;
