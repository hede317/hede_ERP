-- 报表定义表补软删列（供通用单据引擎使用）
ALTER TABLE rpt_definition ADD COLUMN IF NOT EXISTS del_flag character(1) DEFAULT '0';

-- 016: Day 6 —— 报表中心菜单/按钮/词条 + 报工与领料回写工单触发器。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (415, '报', 400, 15, '/system/reports', 'erp/report/index', NULL, 1, 0, 'C', '0', '0', 'rpt:def:list', 'finance', 103, 1, now(), '表')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (772, '新', 415, 1, '', '', NULL, 1, 0, 'F', '0', '0', 'rpt:def:add', '', 103, 1, now(), 'button'),
  (773, '编', 415, 2, '', '', NULL, 1, 0, 'F', '0', '0', 'rpt:def:edit', '', 103, 1, now(), 'button'),
  (774, '删', 415, 3, '', '', NULL, 1, 0, 'F', '0', '0', 'rpt:def:delete', '', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES (1, 415), (1, 772), (1, 773), (1, 774) ON CONFLICT DO NOTHING;
INSERT INTO sys_role_menu (role_id, menu_id) VALUES (4, 415), (4, 772), (4, 773), (4, 774) ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '415', 'zh-CN', '报表中心'),
  ('menu', '415', 'en-US', 'Report Center'),
  ('menu', '415', 'pt-BR', 'Central de Relatórios'),
  ('menu', '415', 'fr-FR', 'Centre de rapports'),
  ('menu', '415', 'ur-PK', 'رپورٹ سینٹر'),
  ('menu', '415', 'bn-BD', 'রিপোর্ট কেন্দ্র'),
  ('menu', '772', 'zh-CN', '新增报表'),
  ('menu', '772', 'en-US', 'New Report'),
  ('menu', '772', 'pt-BR', 'Novo Relatório'),
  ('menu', '772', 'fr-FR', 'Nouveau rapport'),
  ('menu', '772', 'ur-PK', 'نئی رپورٹ'),
  ('menu', '772', 'bn-BD', 'নতুন রিপোর্ট'),
  ('menu', '773', 'zh-CN', '编辑报表'),
  ('menu', '773', 'en-US', 'Edit Report'),
  ('menu', '773', 'pt-BR', 'Editar Relatório'),
  ('menu', '773', 'fr-FR', 'Modifier le rapport'),
  ('menu', '773', 'ur-PK', 'رپورٹ میں ترمیم'),
  ('menu', '773', 'bn-BD', 'রিপোর্ট সম্পাদনা'),
  ('menu', '774', 'zh-CN', '删除报表'),
  ('menu', '774', 'en-US', 'Delete Report'),
  ('menu', '774', 'pt-BR', 'Excluir Relatório'),
  ('menu', '774', 'fr-FR', 'Supprimer le rapport'),
  ('menu', '774', 'ur-PK', 'رپورٹ حذف کریں'),
  ('menu', '774', 'bn-BD', 'রিপোর্ট মুছুন'),
  ('table', 'rpt_definition', 'zh-CN', '报表定义'),
  ('table', 'rpt_definition', 'en-US', 'Report Definitions'),
  ('table', 'rpt_definition', 'pt-BR', 'Definições de Relatório'),
  ('table', 'rpt_definition', 'fr-FR', 'Définitions de rapport'),
  ('table', 'rpt_definition', 'ur-PK', 'رپورٹ تعریفیں'),
  ('table', 'rpt_definition', 'bn-BD', 'রিপোর্ট সংজ্ঞা'),
  ('column', 'code', 'zh-CN', '报表编码'),
  ('column', 'code', 'en-US', 'Report Code'),
  ('column', 'code', 'pt-BR', 'Código'),
  ('column', 'code', 'fr-FR', 'Code'),
  ('column', 'code', 'ur-PK', 'کوڈ'),
  ('column', 'code', 'bn-BD', 'কোড'),
  ('column', 'name', 'zh-CN', '报表名称'),
  ('column', 'name', 'en-US', 'Report Name'),
  ('column', 'name', 'pt-BR', 'Nome'),
  ('column', 'name', 'fr-FR', 'Nom'),
  ('column', 'name', 'ur-PK', 'نام'),
  ('column', 'name', 'bn-BD', 'নাম'),
  ('column', 'kind', 'zh-CN', '类型'),
  ('column', 'kind', 'en-US', 'Kind'),
  ('column', 'kind', 'pt-BR', 'Tipo'),
  ('column', 'kind', 'fr-FR', 'Type'),
  ('column', 'kind', 'ur-PK', 'قسم'),
  ('column', 'kind', 'bn-BD', 'ধরন'),
  ('column', 'draft_json', 'zh-CN', '报表 SQL'),
  ('column', 'draft_json', 'en-US', 'Report SQL'),
  ('column', 'draft_json', 'pt-BR', 'SQL do Relatório'),
  ('column', 'draft_json', 'fr-FR', 'SQL du rapport'),
  ('column', 'draft_json', 'ur-PK', 'رپورٹ SQL'),
  ('column', 'draft_json', 'bn-BD', 'রিপোর্ট SQL')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;

-- 报工审核 → 回写工单完工数量/报废数量（幂等触发器）
CREATE OR REPLACE FUNCTION trg_hederp_work_report_audit() RETURNS trigger AS $$
BEGIN
  IF NEW.report_status = 'AUDITED' AND COALESCE(OLD.report_status, '') <> 'AUDITED' AND NEW.wo_no IS NOT NULL AND NEW.wo_no <> '' THEN
    UPDATE prd_work_order
       SET completed_qty = COALESCE(completed_qty, 0) + COALESCE(NEW.good_qty, 0),
           scrap_qty = COALESCE(scrap_qty, 0) + COALESCE(NEW.scrap_qty, 0),
           update_time = now()
     WHERE wo_no = NEW.wo_no AND del_flag = '0';
  END IF;
  RETURN NEW;
END $$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS hederp_work_report_audit ON prd_work_report;
CREATE TRIGGER hederp_work_report_audit AFTER UPDATE OF report_status ON prd_work_report FOR EACH ROW EXECUTE FUNCTION trg_hederp_work_report_audit();

-- 生产领料确认 → 回写工单已领料数量（issued_qty）
CREATE OR REPLACE FUNCTION trg_hederp_prd_issue_confirm() RETURNS trigger AS $$
DECLARE qty numeric;
BEGIN
  IF NEW.status = 'CONFIRMED' AND COALESCE(OLD.status, '') <> 'CONFIRMED' AND NEW.wo_no IS NOT NULL AND NEW.wo_no <> '' THEN
    SELECT COALESCE(SUM(quantity), 0) INTO qty FROM wm_production_issue_line WHERE issue_id = NEW.issue_id AND del_flag = '0';
    IF qty > 0 THEN
      UPDATE prd_work_order SET issued_qty = COALESCE(issued_qty, 0) + qty, update_time = now() WHERE wo_no = NEW.wo_no AND del_flag = '0';
    END IF;
  END IF;
  RETURN NEW;
END $$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS hederp_prd_issue_confirm ON wm_production_issue;
CREATE TRIGGER hederp_prd_issue_confirm AFTER UPDATE OF status ON wm_production_issue FOR EACH ROW EXECUTE FUNCTION trg_hederp_prd_issue_confirm();
