-- 084: Day 104 —— BPMN 定时事件补全：中间定时捕获事件 / 边界定时事件节点 / 定时启动事件
-- wf_bpmn_timer 统一记录待触发的定时器（CATCH=中间捕获，BOUNDARY=边界事件，START=定时启动）
CREATE TABLE IF NOT EXISTS wf_bpmn_timer (
  timer_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  def_id bigint,
  instance_id bigint,
  node_id varchar(64) NOT NULL,
  attached_node_id varchar(64),
  token_id bigint,
  kind varchar(16) NOT NULL DEFAULT 'CATCH',
  due_time timestamptz NOT NULL,
  interval_seconds bigint,
  repeat_remaining integer,
  status varchar(16) NOT NULL DEFAULT 'PENDING',
  create_time timestamptz DEFAULT now(),
  fire_time timestamptz
);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_timer_due ON wf_bpmn_timer (status, due_time);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_timer_inst ON wf_bpmn_timer (instance_id, status);
