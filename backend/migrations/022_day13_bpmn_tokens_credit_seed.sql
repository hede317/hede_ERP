-- 022: Day 13 —— BPMN 多令牌引擎（并行网关 fork/join）+ 任务令牌关联。
-- 说明：新增 wf_bpmn_token 记录流程实例的活跃令牌，wf_bpmn_task.token_id 关联所属令牌；
-- 仅结构变更（无菜单/词条新增）。全部幂等。

CREATE TABLE IF NOT EXISTS wf_bpmn_token (
  token_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  instance_id bigint NOT NULL,
  node_id varchar(64) NOT NULL,
  status varchar(16) NOT NULL DEFAULT 'ACTIVE',
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_token_inst ON wf_bpmn_token (instance_id, status);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_token_node ON wf_bpmn_token (instance_id, node_id, status);

ALTER TABLE wf_bpmn_task ADD COLUMN IF NOT EXISTS token_id bigint;
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_task_token ON wf_bpmn_task (token_id);
