-- Day 102：成本结转跨期间/科目——按仓库（或默认）配置结转凭证的借方/贷方科目
CREATE TABLE IF NOT EXISTS fin_cost_account_rule (
    rule_id bigint PRIMARY KEY,
    tenant_id varchar(20) NOT NULL DEFAULT '000000',
    rule_name varchar(128),
    warehouse_id bigint,
    debit_account_code varchar(64) NOT NULL,
    credit_account_code varchar(64) NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    remark varchar(255),
    create_by bigint,
    create_time timestamptz DEFAULT now(),
    update_by bigint,
    update_time timestamptz DEFAULT now(),
    del_flag char(1) DEFAULT '0'
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_fin_cost_account_rule_tenant_wh
    ON fin_cost_account_rule (tenant_id, COALESCE(warehouse_id, 0)) WHERE del_flag = '0';
