-- 023: Day 14 —— 未完成项继续完善：
-- BPMN 定时边界/表单校验（wf_bpmn_task.due_time）、行级数据权限（sys_data_scope）、
-- AQL 抽样计划（ext_qc_sampling_plan）、事件队列延迟/死信（ext_event_message.available_time）与热点索引。
-- 仅结构与索引变更（无菜单/词条新增）。全部幂等。

ALTER TABLE wf_bpmn_task ADD COLUMN IF NOT EXISTS due_time timestamptz;
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_task_due ON wf_bpmn_task (tenant_id, status, due_time);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_instance_bkey ON wf_bpmn_instance (tenant_id, business_key);

CREATE TABLE IF NOT EXISTS sys_data_scope (
  scope_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  role_key varchar(100) NOT NULL,
  resource varchar(64) NOT NULL,
  scope_type varchar(16) NOT NULL DEFAULT 'ALL',
  remark varchar(500),
  create_by bigint,
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_sys_data_scope ON sys_data_scope (tenant_id, role_key, resource);

CREATE TABLE IF NOT EXISTS ext_qc_sampling_plan (
  plan_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  plan_code varchar(64) NOT NULL,
  plan_name varchar(128) NOT NULL,
  material_id bigint,
  material_code varchar(64),
  material_name varchar(200),
  inspection_type varchar(16) NOT NULL DEFAULT 'ALL',
  aql varchar(32),
  lot_min numeric(18,4) DEFAULT 0,
  lot_max numeric(18,4),
  sample_size numeric(18,4) NOT NULL DEFAULT 0,
  accept_qty numeric(18,4) NOT NULL DEFAULT 0,
  reject_qty numeric(18,4) NOT NULL DEFAULT 0,
  status varchar(16) NOT NULL DEFAULT 'ACTIVE',
  remark varchar(500),
  create_dept bigint,
  create_by bigint,
  create_time timestamptz DEFAULT now(),
  update_by bigint,
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE INDEX IF NOT EXISTS idx_ext_qc_sampling_plan_mat ON ext_qc_sampling_plan (tenant_id, inspection_type, material_id);

ALTER TABLE ext_event_message ADD COLUMN IF NOT EXISTS available_time timestamptz DEFAULT now();
UPDATE ext_event_message SET available_time = COALESCE(create_time, now()) WHERE available_time IS NULL;
CREATE INDEX IF NOT EXISTS idx_ext_event_message_due ON ext_event_message (tenant_id, status, available_time);

CREATE INDEX IF NOT EXISTS idx_so_header_sales_rep ON so_sales_order_header (sales_rep_id);
CREATE INDEX IF NOT EXISTS idx_wm_stock_reservation_tenant ON wm_stock_reservation (tenant_id, status);
CREATE INDEX IF NOT EXISTS idx_sys_oper_log_tenant_time ON sys_oper_log (tenant_id, oper_time DESC);
