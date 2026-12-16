-- Nexus-ERP Rust 骨架：只建立模块边界与少量示例表，用于验证 PostgreSQL 通路。

CREATE TABLE IF NOT EXISTS core_module (
    id      BIGSERIAL PRIMARY KEY,
    code    TEXT NOT NULL UNIQUE,
    name    TEXT NOT NULL,
    domain  TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE IF NOT EXISTS erp_material (
    id         BIGSERIAL PRIMARY KEY,
    tenant_id  BIGINT NOT NULL DEFAULT 1,
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    spec       TEXT,
    unit       TEXT NOT NULL DEFAULT 'EA',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS mes_work_order (
    id          BIGSERIAL PRIMARY KEY,
    tenant_id   BIGINT NOT NULL DEFAULT 1,
    code        TEXT NOT NULL UNIQUE,
    material_id BIGINT NOT NULL,
    quantity    BIGINT NOT NULL DEFAULT 0,
    status      TEXT NOT NULL DEFAULT 'DRAFT',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS iot_device (
    id           BIGSERIAL PRIMARY KEY,
    tenant_id    BIGINT NOT NULL DEFAULT 1,
    code         TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'OFFLINE',
    last_seen_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS ai_agent (
    id         BIGSERIAL PRIMARY KEY,
    tenant_id  BIGINT NOT NULL,
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    model      TEXT NOT NULL,
    enabled    BOOLEAN NOT NULL DEFAULT TRUE
);

INSERT INTO core_module (code, name, domain, enabled) VALUES
  ('system', '系统管理', 'system', true),
  ('erp', 'ERP 业务', 'erp', true),
  ('mes', 'MES 制造执行', 'mes', true),
  ('iot', 'IoT 设备接入', 'iot', true),
  ('ai', 'AI 智能助手', 'ai', true)
ON CONFLICT (code) DO NOTHING;

INSERT INTO erp_material (tenant_id, code, name, spec, unit) VALUES
  (1, 'MAT-001', '示例物料', 'SPEC-A', 'PCS')
ON CONFLICT (code) DO NOTHING;

INSERT INTO mes_work_order (tenant_id, code, material_id, quantity, status) VALUES
  (1, 'WO-001', 1, 100, 'CREATED')
ON CONFLICT (code) DO NOTHING;

INSERT INTO iot_device (tenant_id, code, name, status) VALUES
  (1, 'DEV-001', '示例设备', 'ONLINE')
ON CONFLICT (code) DO NOTHING;

INSERT INTO ai_agent (tenant_id, code, name, model, enabled) VALUES
  (1, 'erp-query', 'ERP 数据问答', 'deepseek-chat', true)
ON CONFLICT (code) DO NOTHING;
