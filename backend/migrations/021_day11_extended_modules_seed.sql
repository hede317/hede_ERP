-- 021: Day 11 —— 剩余未复刻模块轻量闭环：BPMN 引擎 / MES 扩展 / IoT / AI 分段与 Agent / IM 群聊 /
-- 支付退款 / 园区站点 / 报表模板 / 事件队列；MRP 替代料列与工单状态联动触发器。全部幂等。

-- ---------- BPMN 流程引擎 ----------
CREATE TABLE IF NOT EXISTS wf_bpmn_definition (
  def_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  def_key varchar(64) NOT NULL,
  name varchar(128) NOT NULL,
  version integer NOT NULL DEFAULT 1,
  bpmn_json text NOT NULL,
  status varchar(16) NOT NULL DEFAULT 'ACTIVE',
  create_by bigint,
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_def_key ON wf_bpmn_definition (tenant_id, def_key, version);
CREATE TABLE IF NOT EXISTS wf_bpmn_instance (
  instance_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  def_id bigint NOT NULL,
  def_key varchar(64),
  business_key varchar(128),
  current_node_id varchar(64),
  status varchar(16) NOT NULL DEFAULT 'RUNNING',
  variables jsonb DEFAULT '{}'::jsonb,
  starter_id bigint,
  starter_name varchar(64),
  create_time timestamptz DEFAULT now(),
  end_time timestamptz
);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_inst_tenant ON wf_bpmn_instance (tenant_id, status);
CREATE TABLE IF NOT EXISTS wf_bpmn_task (
  task_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  instance_id bigint NOT NULL,
  node_id varchar(64) NOT NULL,
  task_name varchar(128),
  assignee_id bigint,
  assignee_role varchar(64),
  assignee_name varchar(64),
  status varchar(16) NOT NULL DEFAULT 'PENDING',
  decision varchar(16),
  comment varchar(500),
  create_time timestamptz DEFAULT now(),
  complete_time timestamptz,
  complete_by bigint
);
CREATE INDEX IF NOT EXISTS idx_wf_bpmn_task_inst ON wf_bpmn_task (instance_id, node_id, status);

-- ---------- MES 扩展：设备点检 / 安灯 ----------
CREATE TABLE IF NOT EXISTS ext_eq_inspection (
  inspection_id bigint PRIMARY KEY,
  inspection_no varchar(64) NOT NULL,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  equipment_id bigint,
  equipment_code varchar(64),
  equipment_name varchar(128),
  inspection_type varchar(20) NOT NULL DEFAULT 'CHECK',
  plan_date date,
  inspector_name varchar(64),
  result varchar(20) NOT NULL DEFAULT 'PENDING',
  items_json text,
  remark varchar(500),
  status varchar(20) NOT NULL DEFAULT 'PLANNED',
  create_by bigint,
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_eq_inspection_no UNIQUE (inspection_no, tenant_id)
);
CREATE TABLE IF NOT EXISTS ext_mes_andon (
  andon_id bigint PRIMARY KEY,
  andon_no varchar(64) NOT NULL,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  workshop_name varchar(128),
  equipment_name varchar(128),
  andon_type varchar(32) NOT NULL DEFAULT 'EQUIPMENT',
  priority varchar(16) DEFAULT 'NORMAL',
  description varchar(500),
  reported_by varchar(64),
  start_time timestamptz DEFAULT now(),
  end_time timestamptz,
  duration_minutes numeric(12,2) DEFAULT 0,
  status varchar(16) NOT NULL DEFAULT 'OPEN',
  create_by bigint,
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_mes_andon_no UNIQUE (andon_no, tenant_id)
);

-- ---------- IoT 平台轻量闭环 ----------
CREATE TABLE IF NOT EXISTS ext_iot_product_model (
  model_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  product_key varchar(64) NOT NULL,
  model_name varchar(128),
  model_version varchar(32) DEFAULT '1.0',
  properties_json text,
  services_json text,
  events_json text,
  status varchar(16) DEFAULT 'ACTIVE',
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_iot_product_model UNIQUE (product_key, tenant_id)
);
CREATE TABLE IF NOT EXISTS ext_iot_alert_rule (
  rule_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  rule_name varchar(128) NOT NULL,
  product_key varchar(64),
  metric varchar(64) NOT NULL,
  operator varchar(8) NOT NULL DEFAULT '>',
  threshold numeric(18,4) NOT NULL DEFAULT 0,
  level varchar(16) DEFAULT 'WARN',
  notify_channel varchar(64) DEFAULT 'IN_APP',
  enabled smallint DEFAULT 1,
  status varchar(16) DEFAULT 'ACTIVE',
  remark varchar(500),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE TABLE IF NOT EXISTS ext_iot_alert_record (
  record_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  rule_id bigint NOT NULL,
  rule_name varchar(128),
  metric varchar(64),
  metric_value numeric(18,4),
  level varchar(16),
  message varchar(500),
  create_time timestamptz DEFAULT now()
);
CREATE TABLE IF NOT EXISTS ext_iot_firmware (
  firmware_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  firmware_name varchar(128) NOT NULL,
  version varchar(32) NOT NULL,
  product_key varchar(64),
  file_url varchar(255),
  file_size bigint DEFAULT 0,
  checksum varchar(128),
  status varchar(16) DEFAULT 'DRAFT',
  released_at timestamptz,
  remark varchar(500),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE TABLE IF NOT EXISTS ext_iot_video_channel (
  channel_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  channel_name varchar(128) NOT NULL,
  device_code varchar(64),
  stream_url varchar(255),
  protocol varchar(16) DEFAULT 'RTSP',
  status varchar(16) DEFAULT 'OFFLINE',
  remark varchar(500),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);

-- ---------- AI 分段与 Agent ----------
CREATE TABLE IF NOT EXISTS ext_ai_chunk (
  chunk_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  doc_id bigint NOT NULL,
  chunk_no integer NOT NULL,
  content text NOT NULL,
  embedding text,
  tokens integer DEFAULT 0,
  create_time timestamptz DEFAULT now(),
  CONSTRAINT uq_ext_ai_chunk UNIQUE (doc_id, chunk_no, tenant_id)
);
CREATE TABLE IF NOT EXISTS ext_ai_agent (
  agent_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  agent_name varchar(128) NOT NULL,
  model varchar(64) DEFAULT 'default',
  system_prompt text,
  tools_json text,
  status varchar(16) DEFAULT 'ACTIVE',
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_ai_agent UNIQUE (agent_name, tenant_id)
);

-- ---------- IM 群聊 ----------
CREATE TABLE IF NOT EXISTS ext_chat_group (
  group_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  group_name varchar(128) NOT NULL,
  owner_id bigint,
  owner_name varchar(64),
  member_count integer DEFAULT 0,
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE TABLE IF NOT EXISTS ext_chat_member (
  id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  group_id bigint NOT NULL,
  user_id bigint NOT NULL,
  user_name varchar(64),
  join_time timestamptz DEFAULT now(),
  CONSTRAINT uq_ext_chat_member UNIQUE (group_id, user_id)
);
CREATE TABLE IF NOT EXISTS ext_chat_message (
  message_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  group_id bigint NOT NULL,
  sender_id bigint,
  sender_name varchar(64),
  content text NOT NULL,
  msg_type varchar(16) DEFAULT 'TEXT',
  create_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);
CREATE INDEX IF NOT EXISTS idx_ext_chat_message_group ON ext_chat_message (group_id, message_id);

-- ---------- 支付退款 ----------
CREATE TABLE IF NOT EXISTS ext_pay_refund (
  refund_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  refund_no varchar(64) NOT NULL,
  order_id bigint NOT NULL,
  order_number varchar(64),
  channel varchar(32) DEFAULT 'MOCK',
  amount numeric(18,2) NOT NULL,
  reason varchar(255),
  status varchar(16) DEFAULT 'SUCCESS',
  operator varchar(64),
  create_time timestamptz DEFAULT now(),
  CONSTRAINT uq_ext_pay_refund_no UNIQUE (refund_no, tenant_id)
);

-- ---------- 报表模板 / 设计器 ----------
CREATE TABLE IF NOT EXISTS ext_rpt_template (
  template_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  template_name varchar(128) NOT NULL,
  report_id bigint,
  scene varchar(16) DEFAULT 'PRINT',
  config_json text NOT NULL,
  status varchar(16) DEFAULT 'ACTIVE',
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0'
);

-- ---------- 园区 / 站点 ----------
CREATE TABLE IF NOT EXISTS ext_campus (
  campus_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  campus_code varchar(64) NOT NULL,
  campus_name varchar(128) NOT NULL,
  address varchar(255),
  manager_name varchar(64),
  status varchar(16) DEFAULT 'ACTIVE',
  remark varchar(500),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_campus_code UNIQUE (campus_code, tenant_id)
);
CREATE TABLE IF NOT EXISTS ext_station (
  station_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  campus_id bigint,
  station_code varchar(64) NOT NULL,
  station_name varchar(128) NOT NULL,
  station_type varchar(32) DEFAULT 'WORKSTATION',
  location varchar(128),
  status varchar(16) DEFAULT 'ACTIVE',
  remark varchar(500),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  del_flag char(1) DEFAULT '0',
  CONSTRAINT uq_ext_station_code UNIQUE (station_code, tenant_id)
);

-- ---------- 事件队列（RocketMQ 轻量替代） ----------
CREATE TABLE IF NOT EXISTS ext_event_message (
  message_id bigint PRIMARY KEY,
  tenant_id varchar(20) NOT NULL DEFAULT '000000',
  topic varchar(64) NOT NULL,
  tag varchar(64),
  payload text NOT NULL,
  status varchar(16) NOT NULL DEFAULT 'PENDING',
  retry_count integer DEFAULT 0,
  max_retry integer DEFAULT 3,
  consumer_group varchar(64),
  create_time timestamptz DEFAULT now(),
  update_time timestamptz DEFAULT now(),
  consumed_at timestamptz
);
CREATE INDEX IF NOT EXISTS idx_ext_event_message_topic ON ext_event_message (tenant_id, topic, status);


-- ---------- 单据引擎所需审计列补齐（新建 ext_* 轻量表） ----------
ALTER TABLE ext_eq_inspection ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_eq_inspection ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_eq_inspection ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_mes_andon ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_mes_andon ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_iot_product_model ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_iot_product_model ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_iot_product_model ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_iot_alert_rule ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_iot_alert_rule ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_iot_alert_rule ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_iot_firmware ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_iot_firmware ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_iot_firmware ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_iot_video_channel ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_iot_video_channel ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_iot_video_channel ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_ai_agent ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_ai_agent ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_ai_agent ADD COLUMN IF NOT EXISTS create_dept bigint;
ALTER TABLE ext_rpt_template ADD COLUMN IF NOT EXISTS create_by bigint;
ALTER TABLE ext_rpt_template ADD COLUMN IF NOT EXISTS update_by bigint;
ALTER TABLE ext_rpt_template ADD COLUMN IF NOT EXISTS create_dept bigint;

-- ---------- MRP 明细替代料建议列 ----------
ALTER TABLE prd_material_requirement_detail ADD COLUMN IF NOT EXISTS alt_material_id bigint;
ALTER TABLE prd_material_requirement_detail ADD COLUMN IF NOT EXISTS alt_material_code varchar(64);
ALTER TABLE prd_material_requirement_detail ADD COLUMN IF NOT EXISTS alt_material_name varchar(128);
ALTER TABLE prd_material_requirement_detail ADD COLUMN IF NOT EXISTS alt_available_quantity numeric(18,4);

-- ---------- 报工/领料驱动工单状态流转（扩展现有触发器函数） ----------
CREATE OR REPLACE FUNCTION public.trg_hederp_work_report_audit()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
BEGIN
  IF NEW.report_status = 'AUDITED' AND COALESCE(OLD.report_status, '') <> 'AUDITED' AND NEW.wo_no IS NOT NULL AND NEW.wo_no <> '' THEN
    UPDATE prd_work_order
       SET completed_qty = COALESCE(completed_qty, 0) + COALESCE(NEW.good_qty, 0),
           scrap_qty = COALESCE(scrap_qty, 0) + COALESCE(NEW.scrap_qty, 0),
           wo_status = CASE WHEN wo_status = 'RELEASED' THEN 'IN_PROGRESS' ELSE wo_status END,
           actual_start_date = CASE WHEN wo_status = 'RELEASED' AND actual_start_date IS NULL THEN now() ELSE actual_start_date END,
           update_time = now()
     WHERE wo_no = NEW.wo_no AND del_flag = '0';
    UPDATE prd_work_order
       SET wo_status = 'COMPLETED',
           actual_end_date = COALESCE(actual_end_date, now()),
           update_time = now()
     WHERE wo_no = NEW.wo_no AND del_flag = '0'
       AND COALESCE(planned_qty, 0) > 0
       AND COALESCE(completed_qty, 0) >= COALESCE(planned_qty, 0)
       AND wo_status IN ('RELEASED', 'IN_PROGRESS');
  END IF;
  RETURN NEW;
END $function$;

CREATE OR REPLACE FUNCTION public.trg_hederp_prd_issue_confirm()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
DECLARE qty numeric;
BEGIN
  IF NEW.status = 'CONFIRMED' AND COALESCE(OLD.status, '') <> 'CONFIRMED' AND NEW.wo_no IS NOT NULL AND NEW.wo_no <> '' THEN
    SELECT COALESCE(SUM(quantity), 0) INTO qty FROM wm_production_issue_line WHERE issue_id = NEW.issue_id AND del_flag = '0';
    IF qty > 0 THEN
      UPDATE prd_work_order
         SET issued_qty = COALESCE(issued_qty, 0) + qty,
             wo_status = CASE WHEN wo_status = 'RELEASED' THEN 'IN_PROGRESS' ELSE wo_status END,
             actual_start_date = CASE WHEN wo_status = 'RELEASED' AND actual_start_date IS NULL THEN now() ELSE actual_start_date END,
             update_time = now()
       WHERE wo_no = NEW.wo_no AND del_flag = '0';
    END IF;
  END IF;
  RETURN NEW;
END $function$;

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (424, '流程引擎', 400, 24, '/system/bpmn', 'system/bpmn', NULL, 1, 0, 'C', '0', '0', 'system:bpmn:list', 'flow', 103, 1, now(), 'BPMN Engine'),
  (425, '即时通讯', 400, 25, '/system/chat', 'system/chat', NULL, 1, 0, 'C', '0', '0', 'im:chat:list', 'message', 103, 1, now(), 'Chat'),
  (426, '园区与站点', 400, 26, '/system/campus', 'system/campus', NULL, 1, 0, 'C', '0', '0', 'system:campus:list', 'warehouse', 103, 1, now(), 'Campus & Stations'),
  (754, '过程检验', 600, 54, '/prd/ipqc', 'erp/ipqc/index', NULL, 1, 0, 'C', '0', '0', 'qc:ipqc:list', 'shield', 103, 1, now(), 'IPQC'),
  (755, '出货检验', 600, 55, '/prd/oqc', 'erp/oqc/index', NULL, 1, 0, 'C', '0', '0', 'qc:oqc:list', 'shield', 103, 1, now(), 'OQC'),
  (756, '设备点检', 600, 56, '/prd/eq-inspection', 'erp/eq_inspection/index', NULL, 1, 0, 'C', '0', '0', 'eq:inspection:list', 'shield', 103, 1, now(), 'Equipment Inspection'),
  (757, '安灯管理', 600, 57, '/prd/andon', 'erp/andon/index', NULL, 1, 0, 'C', '0', '0', 'mes:andon:list', 'alert', 103, 1, now(), 'Andon'),
  (758, 'MES 分析', 600, 58, '/prd/mes-analysis', 'erp/mes_analysis/index', NULL, 1, 0, 'C', '0', '0', 'mes:analysis:list', 'chart', 103, 1, now(), 'MES Analytics')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES (1, 424), (1, 425), (1, 426), (1, 754), (1, 755), (1, 756), (1, 757), (1, 758) ON CONFLICT DO NOTHING;

INSERT INTO sys_role_menu (role_id, menu_id) VALUES (3, 754), (3, 755), (3, 756), (3, 757), (3, 758) ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '424', 'zh-CN', '流程引擎'),
  ('menu', '424', 'en-US', 'BPMN Engine'),
  ('menu', '424', 'pt-BR', 'Motor BPMN'),
  ('menu', '424', 'fr-FR', 'Moteur BPMN'),
  ('menu', '424', 'ur-PK', 'BPMN انجن'),
  ('menu', '424', 'bn-BD', 'BPMN ইঞ্জিন'),
  ('menu', '425', 'zh-CN', '即时通讯'),
  ('menu', '425', 'en-US', 'Chat'),
  ('menu', '425', 'pt-BR', 'Chat'),
  ('menu', '425', 'fr-FR', 'Messagerie'),
  ('menu', '425', 'ur-PK', 'چیٹ'),
  ('menu', '425', 'bn-BD', 'চ্যাট'),
  ('menu', '426', 'zh-CN', '园区与站点'),
  ('menu', '426', 'en-US', 'Campus & Stations'),
  ('menu', '426', 'pt-BR', 'Campus e Estações'),
  ('menu', '426', 'fr-FR', 'Campus et sites'),
  ('menu', '426', 'ur-PK', 'کیمپس اور اسٹیشنز'),
  ('menu', '426', 'bn-BD', 'ক্যাম্পাস ও স্টেশন'),
  ('menu', '754', 'zh-CN', '过程检验'),
  ('menu', '754', 'en-US', 'IPQC'),
  ('menu', '754', 'pt-BR', 'IPQC'),
  ('menu', '754', 'fr-FR', 'IPQC'),
  ('menu', '754', 'ur-PK', 'IPQC'),
  ('menu', '754', 'bn-BD', 'IPQC'),
  ('menu', '755', 'zh-CN', '出货检验'),
  ('menu', '755', 'en-US', 'OQC'),
  ('menu', '755', 'pt-BR', 'OQC'),
  ('menu', '755', 'fr-FR', 'OQC'),
  ('menu', '755', 'ur-PK', 'OQC'),
  ('menu', '755', 'bn-BD', 'OQC'),
  ('menu', '756', 'zh-CN', '设备点检'),
  ('menu', '756', 'en-US', 'Equipment Inspection'),
  ('menu', '756', 'pt-BR', 'Inspeção de Equipamentos'),
  ('menu', '756', 'fr-FR', 'Inspection des équipements'),
  ('menu', '756', 'ur-PK', 'آلات کا معائنہ'),
  ('menu', '756', 'bn-BD', 'সরঞ্জাম পরিদর্শন'),
  ('menu', '757', 'zh-CN', '安灯管理'),
  ('menu', '757', 'en-US', 'Andon'),
  ('menu', '757', 'pt-BR', 'Andon'),
  ('menu', '757', 'fr-FR', 'Andon'),
  ('menu', '757', 'ur-PK', 'اینڈون'),
  ('menu', '757', 'bn-BD', 'অ্যান্ডন'),
  ('menu', '758', 'zh-CN', 'MES 分析'),
  ('menu', '758', 'en-US', 'MES Analytics'),
  ('menu', '758', 'pt-BR', 'Análise MES'),
  ('menu', '758', 'fr-FR', 'Analyse MES'),
  ('menu', '758', 'ur-PK', 'MES تجزیہ'),
  ('menu', '758', 'bn-BD', 'MES বিশ্লেষণ'),
  ('status', 'oqc.PENDING', 'zh-CN', '待检验'),
  ('status', 'oqc.PENDING', 'en-US', 'Pending'),
  ('status', 'oqc.PENDING', 'pt-BR', 'Pendente'),
  ('status', 'oqc.PENDING', 'fr-FR', 'En attente'),
  ('status', 'oqc.PENDING', 'ur-PK', 'زیر التوا'),
  ('status', 'oqc.PENDING', 'bn-BD', 'অপেক্ষমাণ'),
  ('status', 'oqc.PASS', 'zh-CN', '合格'),
  ('status', 'oqc.PASS', 'en-US', 'Pass'),
  ('status', 'oqc.PASS', 'pt-BR', 'Aprovado'),
  ('status', 'oqc.PASS', 'fr-FR', 'Conforme'),
  ('status', 'oqc.PASS', 'ur-PK', 'قبول'),
  ('status', 'oqc.PASS', 'bn-BD', 'উত্তীর্ণ'),
  ('status', 'oqc.FAIL', 'zh-CN', '不合格'),
  ('status', 'oqc.FAIL', 'en-US', 'Fail'),
  ('status', 'oqc.FAIL', 'pt-BR', 'Reprovado'),
  ('status', 'oqc.FAIL', 'fr-FR', 'Non conforme'),
  ('status', 'oqc.FAIL', 'ur-PK', 'ناکام'),
  ('status', 'oqc.FAIL', 'bn-BD', 'ব্যর্থ'),
  ('status', 'inspection.PLANNED', 'zh-CN', '已计划'),
  ('status', 'inspection.PLANNED', 'en-US', 'Planned'),
  ('status', 'inspection.PLANNED', 'pt-BR', 'Planejado'),
  ('status', 'inspection.PLANNED', 'fr-FR', 'Planifié'),
  ('status', 'inspection.PLANNED', 'ur-PK', 'منصوبہ'),
  ('status', 'inspection.PLANNED', 'bn-BD', 'পরিকল্পিত'),
  ('status', 'inspection.DONE', 'zh-CN', '已完成'),
  ('status', 'inspection.DONE', 'en-US', 'Done'),
  ('status', 'inspection.DONE', 'pt-BR', 'Concluído'),
  ('status', 'inspection.DONE', 'fr-FR', 'Terminé'),
  ('status', 'inspection.DONE', 'ur-PK', 'مکمل'),
  ('status', 'inspection.DONE', 'bn-BD', 'সম্পন্ন'),
  ('status', 'inspection.OVERDUE', 'zh-CN', '已逾期'),
  ('status', 'inspection.OVERDUE', 'en-US', 'Overdue'),
  ('status', 'inspection.OVERDUE', 'pt-BR', 'Atrasado'),
  ('status', 'inspection.OVERDUE', 'fr-FR', 'En retard'),
  ('status', 'inspection.OVERDUE', 'ur-PK', 'تاخیر'),
  ('status', 'inspection.OVERDUE', 'bn-BD', 'মেয়াদোত্তীর্ণ'),
  ('status', 'andon.OPEN', 'zh-CN', '待处理'),
  ('status', 'andon.OPEN', 'en-US', 'Open'),
  ('status', 'andon.OPEN', 'pt-BR', 'Aberto'),
  ('status', 'andon.OPEN', 'fr-FR', 'Ouvert'),
  ('status', 'andon.OPEN', 'ur-PK', 'کھلا'),
  ('status', 'andon.OPEN', 'bn-BD', 'খোলা'),
  ('status', 'andon.CLOSED', 'zh-CN', '已关闭'),
  ('status', 'andon.CLOSED', 'en-US', 'Closed'),
  ('status', 'andon.CLOSED', 'pt-BR', 'Fechado'),
  ('status', 'andon.CLOSED', 'fr-FR', 'Fermé'),
  ('status', 'andon.CLOSED', 'ur-PK', 'بند'),
  ('status', 'andon.CLOSED', 'bn-BD', 'বন্ধ'),
  ('table', 'wf_bpmn_definition', 'zh-CN', 'BPMN 流程定义'),
  ('table', 'wf_bpmn_definition', 'en-US', 'BPMN Definitions'),
  ('table', 'wf_bpmn_definition', 'pt-BR', 'Definições BPMN'),
  ('table', 'wf_bpmn_definition', 'fr-FR', 'Définitions BPMN'),
  ('table', 'wf_bpmn_definition', 'ur-PK', 'BPMN تعریفیں'),
  ('table', 'wf_bpmn_definition', 'bn-BD', 'BPMN সংজ্ঞা'),
  ('table', 'wf_bpmn_instance', 'zh-CN', '流程实例'),
  ('table', 'wf_bpmn_instance', 'en-US', 'Process Instances'),
  ('table', 'wf_bpmn_instance', 'pt-BR', 'Instâncias de Processo'),
  ('table', 'wf_bpmn_instance', 'fr-FR', 'Instances de processus'),
  ('table', 'wf_bpmn_instance', 'ur-PK', 'عمل کے نمونے'),
  ('table', 'wf_bpmn_instance', 'bn-BD', 'প্রক্রিয়া দৃষ্টান্ত'),
  ('table', 'wf_bpmn_task', 'zh-CN', '流程任务'),
  ('table', 'wf_bpmn_task', 'en-US', 'Process Tasks'),
  ('table', 'wf_bpmn_task', 'pt-BR', 'Tarefas de Processo'),
  ('table', 'wf_bpmn_task', 'fr-FR', 'Tâches de processus'),
  ('table', 'wf_bpmn_task', 'ur-PK', 'عمل کے کام'),
  ('table', 'wf_bpmn_task', 'bn-BD', 'প্রক্রিয়া কাজ'),
  ('table', 'ext_eq_inspection', 'zh-CN', '设备点检'),
  ('table', 'ext_eq_inspection', 'en-US', 'Equipment Inspections'),
  ('table', 'ext_eq_inspection', 'pt-BR', 'Inspeções de Equipamentos'),
  ('table', 'ext_eq_inspection', 'fr-FR', 'Inspections d''équipements'),
  ('table', 'ext_eq_inspection', 'ur-PK', 'آلات معائنہ'),
  ('table', 'ext_eq_inspection', 'bn-BD', 'সরঞ্জাম পরিদর্শন'),
  ('table', 'ext_mes_andon', 'zh-CN', '安灯事件'),
  ('table', 'ext_mes_andon', 'en-US', 'Andon Events'),
  ('table', 'ext_mes_andon', 'pt-BR', 'Eventos Andon'),
  ('table', 'ext_mes_andon', 'fr-FR', 'Événements Andon'),
  ('table', 'ext_mes_andon', 'ur-PK', 'اینڈون واقعات'),
  ('table', 'ext_mes_andon', 'bn-BD', 'অ্যান্ডন ইভেন্ট'),
  ('table', 'ext_iot_product_model', 'zh-CN', 'IoT 物模型'),
  ('table', 'ext_iot_product_model', 'en-US', 'IoT Product Models'),
  ('table', 'ext_iot_product_model', 'pt-BR', 'Modelos de Produto IoT'),
  ('table', 'ext_iot_product_model', 'fr-FR', 'Modèles produit IoT'),
  ('table', 'ext_iot_product_model', 'ur-PK', 'IoT پروڈکٹ ماڈلز'),
  ('table', 'ext_iot_product_model', 'bn-BD', 'IoT পণ্য মডেল'),
  ('table', 'ext_iot_alert_rule', 'zh-CN', 'IoT 告警规则'),
  ('table', 'ext_iot_alert_rule', 'en-US', 'IoT Alert Rules'),
  ('table', 'ext_iot_alert_rule', 'pt-BR', 'Regras de Alerta IoT'),
  ('table', 'ext_iot_alert_rule', 'fr-FR', 'Règles d''alerte IoT'),
  ('table', 'ext_iot_alert_rule', 'ur-PK', 'IoT الرٹ قواعد'),
  ('table', 'ext_iot_alert_rule', 'bn-BD', 'IoT সতর্কতা নিয়ম'),
  ('table', 'ext_iot_alert_record', 'zh-CN', 'IoT 告警记录'),
  ('table', 'ext_iot_alert_record', 'en-US', 'IoT Alert Records'),
  ('table', 'ext_iot_alert_record', 'pt-BR', 'Registros de Alerta IoT'),
  ('table', 'ext_iot_alert_record', 'fr-FR', 'Enregistrements d''alerte IoT'),
  ('table', 'ext_iot_alert_record', 'ur-PK', 'IoT الرٹ ریکارڈ'),
  ('table', 'ext_iot_alert_record', 'bn-BD', 'IoT সতর্কতা রেকর্ড'),
  ('table', 'ext_iot_firmware', 'zh-CN', 'IoT 固件'),
  ('table', 'ext_iot_firmware', 'en-US', 'IoT Firmware'),
  ('table', 'ext_iot_firmware', 'pt-BR', 'Firmware IoT'),
  ('table', 'ext_iot_firmware', 'fr-FR', 'Firmware IoT'),
  ('table', 'ext_iot_firmware', 'ur-PK', 'IoT فرم ویئر'),
  ('table', 'ext_iot_firmware', 'bn-BD', 'IoT ফার্মওয়্যার'),
  ('table', 'ext_iot_video_channel', 'zh-CN', 'IoT 视频通道'),
  ('table', 'ext_iot_video_channel', 'en-US', 'IoT Video Channels'),
  ('table', 'ext_iot_video_channel', 'pt-BR', 'Canais de Vídeo IoT'),
  ('table', 'ext_iot_video_channel', 'fr-FR', 'Canaux vidéo IoT'),
  ('table', 'ext_iot_video_channel', 'ur-PK', 'IoT ویڈیو چینلز'),
  ('table', 'ext_iot_video_channel', 'bn-BD', 'IoT ভিডিও চ্যানেল'),
  ('table', 'ext_ai_chunk', 'zh-CN', 'AI 文档分段'),
  ('table', 'ext_ai_chunk', 'en-US', 'AI Document Chunks'),
  ('table', 'ext_ai_chunk', 'pt-BR', 'Chunks de Documentos IA'),
  ('table', 'ext_ai_chunk', 'fr-FR', 'Segments de documents IA'),
  ('table', 'ext_ai_chunk', 'ur-PK', 'AI دستاویز حصے'),
  ('table', 'ext_ai_chunk', 'bn-BD', 'AI নথি খণ্ড'),
  ('table', 'ext_ai_agent', 'zh-CN', 'AI Agent'),
  ('table', 'ext_ai_agent', 'en-US', 'AI Agents'),
  ('table', 'ext_ai_agent', 'pt-BR', 'Agentes IA'),
  ('table', 'ext_ai_agent', 'fr-FR', 'Agents IA'),
  ('table', 'ext_ai_agent', 'ur-PK', 'AI ایجنٹس'),
  ('table', 'ext_ai_agent', 'bn-BD', 'AI এজেন্ট'),
  ('table', 'ext_chat_group', 'zh-CN', '聊天群组'),
  ('table', 'ext_chat_group', 'en-US', 'Chat Groups'),
  ('table', 'ext_chat_group', 'pt-BR', 'Grupos de Chat'),
  ('table', 'ext_chat_group', 'fr-FR', 'Groupes de discussion'),
  ('table', 'ext_chat_group', 'ur-PK', 'چیٹ گروپس'),
  ('table', 'ext_chat_group', 'bn-BD', 'চ্যাট গ্রুপ'),
  ('table', 'ext_chat_message', 'zh-CN', '聊天消息'),
  ('table', 'ext_chat_message', 'en-US', 'Chat Messages'),
  ('table', 'ext_chat_message', 'pt-BR', 'Mensagens de Chat'),
  ('table', 'ext_chat_message', 'fr-FR', 'Messages de discussion'),
  ('table', 'ext_chat_message', 'ur-PK', 'چیٹ پیغامات'),
  ('table', 'ext_chat_message', 'bn-BD', 'চ্যাট বার্তা'),
  ('table', 'ext_pay_refund', 'zh-CN', '支付退款'),
  ('table', 'ext_pay_refund', 'en-US', 'Payment Refunds'),
  ('table', 'ext_pay_refund', 'pt-BR', 'Reembolsos'),
  ('table', 'ext_pay_refund', 'fr-FR', 'Remboursements'),
  ('table', 'ext_pay_refund', 'ur-PK', 'ادائیگی واپسی'),
  ('table', 'ext_pay_refund', 'bn-BD', 'পেমেন্ট ফেরত'),
  ('table', 'ext_rpt_template', 'zh-CN', '报表模板'),
  ('table', 'ext_rpt_template', 'en-US', 'Report Templates'),
  ('table', 'ext_rpt_template', 'pt-BR', 'Modelos de Relatório'),
  ('table', 'ext_rpt_template', 'fr-FR', 'Modèles de rapport'),
  ('table', 'ext_rpt_template', 'ur-PK', 'رپورٹ ٹیمپلیٹس'),
  ('table', 'ext_rpt_template', 'bn-BD', 'রিপোর্ট টেমপ্লেট'),
  ('table', 'ext_campus', 'zh-CN', '园区'),
  ('table', 'ext_campus', 'en-US', 'Campuses'),
  ('table', 'ext_campus', 'pt-BR', 'Campi'),
  ('table', 'ext_campus', 'fr-FR', 'Campus'),
  ('table', 'ext_campus', 'ur-PK', 'کیمپس'),
  ('table', 'ext_campus', 'bn-BD', 'ক্যাম্পাস'),
  ('table', 'ext_station', 'zh-CN', '站点'),
  ('table', 'ext_station', 'en-US', 'Stations'),
  ('table', 'ext_station', 'pt-BR', 'Estações'),
  ('table', 'ext_station', 'fr-FR', 'Sites'),
  ('table', 'ext_station', 'ur-PK', 'اسٹیشنز'),
  ('table', 'ext_station', 'bn-BD', 'স্টেশন'),
  ('table', 'ext_event_message', 'zh-CN', '事件消息'),
  ('table', 'ext_event_message', 'en-US', 'Event Messages'),
  ('table', 'ext_event_message', 'pt-BR', 'Mensagens de Evento'),
  ('table', 'ext_event_message', 'fr-FR', 'Messages d''événement'),
  ('table', 'ext_event_message', 'ur-PK', 'ایونٹ پیغامات'),
  ('table', 'ext_event_message', 'bn-BD', 'ইভেন্ট বার্তা')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
