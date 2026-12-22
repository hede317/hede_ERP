-- 029: Day 20 / Batch B-5 —— erp/wm 第五批（PDA 仓储执行）页面与按钮权限种子：
-- 页面 941 PDA 执行台（/wm/pda-exec）；按钮 942 退料核销（wm:materialReturn:edit）、
-- 943 交接核销（wm:materialHandover:edit）、944 撤销移库下架（wm:transfer:cancelTakeoff）。
-- 1 个页面 + 3 个按钮 + 6 条菜单六语言词条，全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (941, 'PDA 执行台', 200, 42, '/wm/pda-exec', 'erp/wm_pda_exec/index', NULL, 1, 0, 'C', '0', '0', 'wm:pda:execute', 'build', 103, 1, now(), 'PDA Execution Workbench')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (942, '退料核销', 885, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:materialReturn:edit', '#', 103, 1, now(), ''),
  (943, '交接核销', 886, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:materialHandover:edit', '#', 103, 1, now(), ''),
  (944, '撤销移库下架', 208, 6, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:transfer:cancelTakeoff', '#', 103, 1, now(), '')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 941), (1, 942), (1, 943), (1, 944),
  (6, 941), (6, 942), (6, 943), (6, 944),
  (3, 941), (3, 942), (3, 943), (3, 944)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '941', 'zh-CN', 'PDA 执行台'),
  ('menu', '941', 'en-US', 'PDA Execution Workbench'),
  ('menu', '941', 'pt-BR', 'Bancada de Execução PDA'),
  ('menu', '941', 'fr-FR', 'Poste d''exécution PDA'),
  ('menu', '941', 'ur-PK', 'PDA ایگزیکیوشن ورک بینچ'),
  ('menu', '941', 'bn-BD', 'PDA নির্বাহন ওয়ার্কবেঞ্চ')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
