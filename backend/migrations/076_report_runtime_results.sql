-- Day 91：报表运行时真实执行落库（运行结果快照 + 导出文件内容）
CREATE TABLE IF NOT EXISTS rpt_run_result (
    run_id BIGINT PRIMARY KEY,
    tenant_id VARCHAR(20) NOT NULL,
    columns_json TEXT NOT NULL,
    rows_json TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_rpt_run_result_tenant
    ON rpt_run_result (tenant_id, run_id);

CREATE TABLE IF NOT EXISTS rpt_export_file (
    job_id BIGINT PRIMARY KEY,
    tenant_id VARCHAR(20) NOT NULL,
    file_name VARCHAR(200) NOT NULL,
    content_type VARCHAR(120) NOT NULL,
    content BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_rpt_export_file_tenant
    ON rpt_export_file (tenant_id, job_id);