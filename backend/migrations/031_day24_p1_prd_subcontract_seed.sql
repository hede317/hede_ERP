-- 031: Day 24 / Batch P-1 —— 委外订单原版导出按钮权限点 prd:subcontract:export。
-- 授予超级管理员与仓管员；既有查询/编辑权限仍兼容。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1004, '导出委外加工', 706, 11, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:subcontract:export', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 1004), (6, 1004), (3, 1004)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '1004', 'zh-CN', '导出委外加工'),
  ('menu', '1004', 'en-US', 'Export Subcontracts'),
  ('menu', '1004', 'pt-BR', 'Exportar Subcontratações'),
  ('menu', '1004', 'fr-FR', 'Exporter les sous-traitances'),
  ('menu', '1004', 'ur-PK', 'سب کنٹریکٹ ایکسپورٹ'),
  ('menu', '1004', 'bn-BD', 'সাবকন্ট্রাক্ট এক্সপোর্ট')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
