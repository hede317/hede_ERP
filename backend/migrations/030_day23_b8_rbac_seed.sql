-- 030: Day 23 / Batch B-8 —— 委外发料 / 收货原版按钮权限点拆分：
-- 1001 prd:subcontract:issue、1002 prd:subcontract:receive、1003 prd:subcontract:query。
-- 授予超级管理员与仓管员（原有 prd:subcontract:edit 仍兼容保留）。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1001, '委外发料', 706, 8, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:subcontract:issue', '#', 103, 1, now(), 'button'),
  (1002, '委外收货', 706, 9, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:subcontract:receive', '#', 103, 1, now(), 'button'),
  (1003, '委外收发查询', 706, 10, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:subcontract:query', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 1001), (1, 1002), (1, 1003),
  (6, 1001), (6, 1002), (6, 1003),
  (3, 1001), (3, 1002), (3, 1003)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '1001', 'zh-CN', '委外发料'),
  ('menu', '1001', 'en-US', 'Subcontract Issue'),
  ('menu', '1001', 'pt-BR', 'Emissão de Subcontratação'),
  ('menu', '1001', 'fr-FR', 'Sortie de sous-traitance'),
  ('menu', '1001', 'ur-PK', 'سب کنٹریکٹ اجراء'),
  ('menu', '1001', 'bn-BD', 'সাবকন্ট্রাক্ট ইস্যু'),
  ('menu', '1002', 'zh-CN', '委外收货'),
  ('menu', '1002', 'en-US', 'Subcontract Receive'),
  ('menu', '1002', 'pt-BR', 'Recebimento de Subcontratação'),
  ('menu', '1002', 'fr-FR', 'Réception de sous-traitance'),
  ('menu', '1002', 'ur-PK', 'سب کنٹریکٹ وصولی'),
  ('menu', '1002', 'bn-BD', 'সাবকন্ট্রাক্ট গ্রহণ'),
  ('menu', '1003', 'zh-CN', '委外收发查询'),
  ('menu', '1003', 'en-US', 'Subcontract Issue & Receive Query'),
  ('menu', '1003', 'pt-BR', 'Consulta de Emissão e Recebimento'),
  ('menu', '1003', 'fr-FR', 'Consultation Émission & Réception'),
  ('menu', '1003', 'ur-PK', 'سب کنٹریکٹ اجراء و وصولی کی تلاش'),
  ('menu', '1003', 'bn-BD', 'সাবকন্ট্রাক্ট ইস্যু ও গ্রহণ অনুসন্ধান')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
