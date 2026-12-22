-- 034: Day 26 / Batch P-4 —— erp/prd 生产工单原版路径的按钮权限点：
-- PrdWorkOrderController / PrdDirectComponentLinkController：prd:work:{list,query,add,edit,remove,export}（1043~1048）
-- 授予超级管理员、仓管员与管理员角色；全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1043, '生产工单列表权限', 601, 12, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:list', '#', 103, 1, now(), 'button'),
  (1044, '生产工单查询', 601, 13, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:query', '#', 103, 1, now(), 'button'),
  (1045, '生产工单新增(新版)', 601, 14, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:add', '#', 103, 1, now(), 'button'),
  (1046, '生产工单编辑(新版)', 601, 15, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:edit', '#', 103, 1, now(), 'button'),
  (1047, '生产工单删除(新版)', 601, 16, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:remove', '#', 103, 1, now(), 'button'),
  (1048, '生产工单导出(新版)', 601, 17, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:work:export', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id)
SELECT r.role_id, g.menu_id FROM (VALUES (1),(3),(6)) AS r(role_id), generate_series(1043, 1048) AS g(menu_id)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '1043', 'zh-CN', '生产工单列表权限'),
  ('menu', '1043', 'en-US', 'Work Order List'),
  ('menu', '1043', 'pt-BR', 'Lista de Ordens de Produção'),
  ('menu', '1043', 'fr-FR', 'Liste des ordres de fabrication'),
  ('menu', '1043', 'ur-PK', 'پیداواری آرڈر فہرست'),
  ('menu', '1043', 'bn-BD', 'উৎপাদন আদেশ তালিকা'),
  ('menu', '1044', 'zh-CN', '生产工单查询'),
  ('menu', '1044', 'en-US', 'Work Order Query'),
  ('menu', '1044', 'pt-BR', 'Consulta de Ordem de Produção'),
  ('menu', '1044', 'fr-FR', 'Consultation de l''ordre de fabrication'),
  ('menu', '1044', 'ur-PK', 'پیداواری آرڈر استفسار'),
  ('menu', '1044', 'bn-BD', 'উৎপাদন আদেশ অনুসন্ধান'),
  ('menu', '1045', 'zh-CN', '生产工单新增(新版)'),
  ('menu', '1045', 'en-US', 'Work Order Add (v2)'),
  ('menu', '1045', 'pt-BR', 'Adicionar Ordem de Produção (v2)'),
  ('menu', '1045', 'fr-FR', 'Ajouter un ordre de fabrication (v2)'),
  ('menu', '1045', 'ur-PK', 'پیداواری آرڈر اضافہ (نیا)'),
  ('menu', '1045', 'bn-BD', 'উৎপাদন আদেশ যোগ (নতুন)'),
  ('menu', '1046', 'zh-CN', '生产工单编辑(新版)'),
  ('menu', '1046', 'en-US', 'Work Order Edit (v2)'),
  ('menu', '1046', 'pt-BR', 'Editar Ordem de Produção (v2)'),
  ('menu', '1046', 'fr-FR', 'Modifier un ordre de fabrication (v2)'),
  ('menu', '1046', 'ur-PK', 'پیداواری آرڈر ترمیم (نیا)'),
  ('menu', '1046', 'bn-BD', 'উৎপাদন আদেশ সম্পাদনা (নতুন)'),
  ('menu', '1047', 'zh-CN', '生产工单删除(新版)'),
  ('menu', '1047', 'en-US', 'Work Order Remove (v2)'),
  ('menu', '1047', 'pt-BR', 'Remover Ordem de Produção (v2)'),
  ('menu', '1047', 'fr-FR', 'Supprimer un ordre de fabrication (v2)'),
  ('menu', '1047', 'ur-PK', 'پیداواری آرڈر حذف (نیا)'),
  ('menu', '1047', 'bn-BD', 'উৎপাদন আদেশ মুছুন (নতুন)'),
  ('menu', '1048', 'zh-CN', '生产工单导出(新版)'),
  ('menu', '1048', 'en-US', 'Work Order Export (v2)'),
  ('menu', '1048', 'pt-BR', 'Exportar Ordem de Produção (v2)'),
  ('menu', '1048', 'fr-FR', 'Exporter un ordre de fabrication (v2)'),
  ('menu', '1048', 'ur-PK', 'پیداواری آرڈر ایکسپورٹ (نیا)'),
  ('menu', '1048', 'bn-BD', 'উৎপাদন আদেশ এক্সপোর্ট (নতুন)')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
