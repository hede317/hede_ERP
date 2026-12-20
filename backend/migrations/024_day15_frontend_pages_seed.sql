-- 024: Day 15 —— 前端补齐页与按钮权限种子：
-- AQL 抽样计划（/prd/sampling-plans）、行级数据作用域（/system/data-scopes）、
-- 事件死信管理（/system/dead-letters）页面 + 按钮权限 + 六语言菜单词条。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (829, 'AQL 抽样计划', 600, 59, '/prd/sampling-plans', 'erp/sampling/index', NULL, 1, 0, 'C', '0', '0', 'qc:sampling:list', 'shield', 103, 1, now(), 'AQL Sampling Plans'),
  (830, '行级数据作用域', 400, 27, '/system/data-scopes', 'system/data-scopes', NULL, 1, 0, 'C', '0', '0', 'system:scope:list', 'shield', 103, 1, now(), 'Row Data Scopes'),
  (831, '事件死信管理', 400, 28, '/system/dead-letters', 'system/dead-letters', NULL, 1, 0, 'C', '0', '0', 'system:event:list', 'log', 103, 1, now(), 'Dead Letter Events')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (832, '新增抽样计划', 829, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qc:sampling:add', '#', 103, 1, now(), ''),
  (833, '编辑抽样计划', 829, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qc:sampling:edit', '#', 103, 1, now(), ''),
  (834, '删除抽样计划', 829, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qc:sampling:delete', '#', 103, 1, now(), ''),
  (835, '新增数据作用域', 830, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'system:scope:add', '#', 103, 1, now(), ''),
  (836, '编辑数据作用域', 830, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'system:scope:edit', '#', 103, 1, now(), ''),
  (837, '删除数据作用域', 830, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'system:scope:delete', '#', 103, 1, now(), ''),
  (838, '死信重放', 831, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'system:event:replay', '#', 103, 1, now(), '')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 829), (1, 830), (1, 831), (1, 832), (1, 833), (1, 834), (1, 835), (1, 836), (1, 837), (1, 838),
  (6, 829), (6, 830), (6, 831), (6, 832), (6, 833), (6, 834), (6, 835), (6, 836), (6, 837), (6, 838),
  (3, 829), (3, 832), (3, 833), (3, 834)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '829', 'zh-CN', 'AQL 抽样计划'),
  ('menu', '829', 'en-US', 'AQL Sampling Plans'),
  ('menu', '829', 'pt-BR', 'Planos de Amostragem AQL'),
  ('menu', '829', 'fr-FR', 'Plans d''échantillonnage AQL'),
  ('menu', '829', 'ur-PK', 'AQL نمونہ منصوبے'),
  ('menu', '829', 'bn-BD', 'AQL স্যাম্পলিং পরিকল্পনা'),
  ('menu', '830', 'zh-CN', '行级数据作用域'),
  ('menu', '830', 'en-US', 'Row Data Scopes'),
  ('menu', '830', 'pt-BR', 'Escopos de Dados'),
  ('menu', '830', 'fr-FR', 'Portées de données'),
  ('menu', '830', 'ur-PK', 'سطری ڈیٹا دائرہ'),
  ('menu', '830', 'bn-BD', 'সারি ডেটা স্কোপ'),
  ('menu', '831', 'zh-CN', '事件死信管理'),
  ('menu', '831', 'en-US', 'Dead Letter Events'),
  ('menu', '831', 'pt-BR', 'Mensagens Mortas'),
  ('menu', '831', 'fr-FR', 'Lettres mortes'),
  ('menu', '831', 'ur-PK', 'ڈیڈ لیٹر پیغامات'),
  ('menu', '831', 'bn-BD', 'ডেড লেটার ইভেন্ট')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
