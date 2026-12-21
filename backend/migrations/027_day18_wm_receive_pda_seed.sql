-- 027: Day 18 / Batch B-3 —— erp/wm 第三批页面与按钮权限种子：
-- 收货入库（/wm/receive）、PDA 作业台（/wm/pda）。
-- 2 个页面（menu_id 888-889）+ 9 个按钮（menu_id 903-911）+ 菜单六语言词条（12 条）。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (888, '收货入库', 200, 36, '/wm/receive', 'erp/wm_receive/index', NULL, 1, 0, 'C', '0', '0', 'wm:receive:list', 'build', 103, 1, now(), 'Material Receiving'),
  (889, 'PDA 作业台', 200, 37, '/wm/pda', 'erp/wm_pda/index', NULL, 1, 0, 'C', '0', '0', 'wm:pda:list', 'build', 103, 1, now(), 'PDA Workbench')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (903, '新增收货单', 888, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:add', '#', 103, 1, now(), ''),
  (904, '编辑收货单', 888, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:edit', '#', 103, 1, now(), ''),
  (905, '删除收货单', 888, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:remove', '#', 103, 1, now(), ''),
  (906, '导出收货单', 888, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:export', '#', 103, 1, now(), ''),
  (907, '提交收货审批', 888, 5, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:submit', '#', 103, 1, now(), ''),
  (908, '上架确认', 888, 6, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:shelf', '#', 103, 1, now(), ''),
  (909, '执行入库', 888, 7, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:receive:execute', '#', 103, 1, now(), ''),
  (910, 'PDA 基础数据同步', 889, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:basedata:sync', '#', 103, 1, now(), ''),
  (911, 'PDA 待办查看', 889, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:pda:todo', '#', 103, 1, now(), '')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 888), (1, 889), (1, 903), (1, 904), (1, 905), (1, 906), (1, 907), (1, 908), (1, 909), (1, 910), (1, 911),
  (6, 888), (6, 889), (6, 903), (6, 904), (6, 905), (6, 906), (6, 907), (6, 908), (6, 909), (6, 910), (6, 911),
  (3, 888), (3, 889), (3, 903), (3, 904), (3, 905), (3, 906), (3, 907), (3, 908), (3, 909), (3, 910), (3, 911)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '888', 'zh-CN', '收货入库'),
  ('menu', '888', 'en-US', 'Material Receiving'),
  ('menu', '888', 'pt-BR', 'Recebimento de Material'),
  ('menu', '888', 'fr-FR', 'Réception de matériaux'),
  ('menu', '888', 'ur-PK', 'مٹیریل وصولی'),
  ('menu', '888', 'bn-BD', 'উপাদান গ্রহণ'),
  ('menu', '889', 'zh-CN', 'PDA 作业台'),
  ('menu', '889', 'en-US', 'PDA Workbench'),
  ('menu', '889', 'pt-BR', 'Bancada PDA'),
  ('menu', '889', 'fr-FR', 'Poste PDA'),
  ('menu', '889', 'ur-PK', 'PDA ورک بینچ'),
  ('menu', '889', 'bn-BD', 'PDA ওয়ার্কবেঞ্চ')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
