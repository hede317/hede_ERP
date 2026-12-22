-- 033: Day 25 / Batch P-3 —— erp/prd 生产计划 / 物料需求原版控制器的按钮权限点：
-- 生产计划 PrdProductionPlanController：prd:plan:{list,query,add,edit,remove,confirm,release,export}（1033~1040）
-- 物料需求 PrdMaterialRequirementController：prd:requirement:{list,query,add,edit,remove,export}（1041~1046）
-- 授予超级管理员、仓管员与管理员角色；全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1033, '生产计划查询', 701, 8, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:plan:query', '#', 103, 1, now(), 'button'),
  (1034, '生产计划导出', 701, 9, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:plan:export', '#', 103, 1, now(), 'button'),
  (1035, '生产计划删除(新版)', 701, 10, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:plan:remove', '#', 103, 1, now(), 'button'),
  (1036, '生产计划列表权限', 701, 11, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:plan:list', '#', 103, 1, now(), 'button'),
  (1037, '物料需求列表', 702, 9, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:list', '#', 103, 1, now(), 'button'),
  (1038, '物料需求详情', 702, 10, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:query', '#', 103, 1, now(), 'button'),
  (1039, '物料需求新增', 702, 11, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:add', '#', 103, 1, now(), 'button'),
  (1040, '物料需求编辑', 702, 12, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:edit', '#', 103, 1, now(), 'button'),
  (1041, '物料需求删除', 702, 13, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:remove', '#', 103, 1, now(), 'button'),
  (1042, '物料需求导出', 702, 14, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:requirement:export', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id)
SELECT r.role_id, g.menu_id FROM (VALUES (1),(3),(6)) AS r(role_id), generate_series(1033, 1042) AS g(menu_id)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '1033', 'zh-CN', '生产计划查询'),
  ('menu', '1033', 'en-US', 'Production Plan Query'),
  ('menu', '1033', 'pt-BR', 'Consulta de Plano de Produção'),
  ('menu', '1033', 'fr-FR', 'Consultation du plan de production'),
  ('menu', '1033', 'ur-PK', 'پیداواری پلان استفسار'),
  ('menu', '1033', 'bn-BD', 'উৎপাদন পরিকল্পনা অনুসন্ধান'),
  ('menu', '1034', 'zh-CN', '生产计划导出'),
  ('menu', '1034', 'en-US', 'Production Plan Export'),
  ('menu', '1034', 'pt-BR', 'Exportar Plano de Produção'),
  ('menu', '1034', 'fr-FR', 'Exporter le plan de production'),
  ('menu', '1034', 'ur-PK', 'پیداواری پلان ایکسپورٹ'),
  ('menu', '1034', 'bn-BD', 'উৎপাদন পরিকল্পনা এক্সপোর্ট'),
  ('menu', '1035', 'zh-CN', '生产计划删除(新版)'),
  ('menu', '1035', 'en-US', 'Production Plan Remove (v2)'),
  ('menu', '1035', 'pt-BR', 'Remover Plano de Produção (v2)'),
  ('menu', '1035', 'fr-FR', 'Supprimer le plan de production (v2)'),
  ('menu', '1035', 'ur-PK', 'پیداواری پلان حذف (نیا)'),
  ('menu', '1035', 'bn-BD', 'উৎপাদন পরিকল্পনা মুছুন (নতুন)'),
  ('menu', '1036', 'zh-CN', '生产计划列表权限'),
  ('menu', '1036', 'en-US', 'Production Plan List'),
  ('menu', '1036', 'pt-BR', 'Lista de Planos de Produção'),
  ('menu', '1036', 'fr-FR', 'Liste des plans de production'),
  ('menu', '1036', 'ur-PK', 'پیداواری پلان فہرست'),
  ('menu', '1036', 'bn-BD', 'উৎপাদন পরিকল্পনা তালিকা'),
  ('menu', '1037', 'zh-CN', '物料需求列表'),
  ('menu', '1037', 'en-US', 'Material Requirement List'),
  ('menu', '1037', 'pt-BR', 'Lista de Requisitos de Material'),
  ('menu', '1037', 'fr-FR', 'Liste des besoins matières'),
  ('menu', '1037', 'ur-PK', 'مواد کی طلب فہرست'),
  ('menu', '1037', 'bn-BD', 'উপাদান চাহিদা তালিকা'),
  ('menu', '1038', 'zh-CN', '物料需求详情'),
  ('menu', '1038', 'en-US', 'Material Requirement Query'),
  ('menu', '1038', 'pt-BR', 'Consulta de Requisito de Material'),
  ('menu', '1038', 'fr-FR', 'Consultation du besoin matière'),
  ('menu', '1038', 'ur-PK', 'مواد کی طلب تفصیل'),
  ('menu', '1038', 'bn-BD', 'উপাদান চাহিদা বিস্তারিত'),
  ('menu', '1039', 'zh-CN', '物料需求新增'),
  ('menu', '1039', 'en-US', 'Material Requirement Add'),
  ('menu', '1039', 'pt-BR', 'Adicionar Requisito de Material'),
  ('menu', '1039', 'fr-FR', 'Ajouter un besoin matière'),
  ('menu', '1039', 'ur-PK', 'مواد کی طلب اضافہ'),
  ('menu', '1039', 'bn-BD', 'উপাদান চাহিদা যোগ'),
  ('menu', '1040', 'zh-CN', '物料需求编辑'),
  ('menu', '1040', 'en-US', 'Material Requirement Edit'),
  ('menu', '1040', 'pt-BR', 'Editar Requisito de Material'),
  ('menu', '1040', 'fr-FR', 'Modifier le besoin matière'),
  ('menu', '1040', 'ur-PK', 'مواد کی طلب ترمیم'),
  ('menu', '1040', 'bn-BD', 'উপাদান চাহিদা সম্পাদনা'),
  ('menu', '1041', 'zh-CN', '物料需求删除'),
  ('menu', '1041', 'en-US', 'Material Requirement Remove'),
  ('menu', '1041', 'pt-BR', 'Remover Requisito de Material'),
  ('menu', '1041', 'fr-FR', 'Supprimer le besoin matière'),
  ('menu', '1041', 'ur-PK', 'مواد کی طلب حذف'),
  ('menu', '1041', 'bn-BD', 'উপাদান চাহিদা মুছুন'),
  ('menu', '1042', 'zh-CN', '物料需求导出'),
  ('menu', '1042', 'en-US', 'Material Requirement Export'),
  ('menu', '1042', 'pt-BR', 'Exportar Requisito de Material'),
  ('menu', '1042', 'fr-FR', 'Exporter le besoin matière'),
  ('menu', '1042', 'ur-PK', 'مواد کی طلب ایکسپورٹ'),
  ('menu', '1042', 'bn-BD', 'উপাদান চাহিদা এক্সপোর্ট')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
