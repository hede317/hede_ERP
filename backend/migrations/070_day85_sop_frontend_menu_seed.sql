-- 070: Day 85 / Batch SOP —— SOP 文档目录（1 目录 + 4 个真实表页面 + 16 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6500, 'SOP 文档', 0, 118, '/sop', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'sop'),
  (6501, 'SOP文档', 6500, 1, '/sop/document', 'generic/sop_document', NULL, 1, 0, 'C', '0', '0', 'sop:table:list', 'system', 103, 1, now(), 'sop'),
  (6502, 'SOP工艺绑定', 6500, 2, '/sop/process-binding', 'generic/sop_process_binding', NULL, 1, 0, 'C', '0', '0', 'sop:table:list', 'system', 103, 1, now(), 'sop'),
  (6503, 'SOP版本', 6500, 3, '/sop/version', 'generic/sop_version', NULL, 1, 0, 'C', '0', '0', 'sop:table:list', 'system', 103, 1, now(), 'sop'),
  (6504, 'SOP查看日志', 6500, 4, '/sop/view-log', 'generic/sop_view_log', NULL, 1, 0, 'C', '0', '0', 'sop:table:list', 'system', 103, 1, now(), 'sop')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8101, '查询', 6501, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:query', '#', 103, 1, now(), 'button'),
  (8102, '新增', 6501, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:add', '#', 103, 1, now(), 'button'),
  (8103, '编辑', 6501, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:edit', '#', 103, 1, now(), 'button'),
  (8104, '删除', 6501, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:remove', '#', 103, 1, now(), 'button'),
  (8105, '查询', 6502, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:query', '#', 103, 1, now(), 'button'),
  (8106, '新增', 6502, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:add', '#', 103, 1, now(), 'button'),
  (8107, '编辑', 6502, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:edit', '#', 103, 1, now(), 'button'),
  (8108, '删除', 6502, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:remove', '#', 103, 1, now(), 'button'),
  (8109, '查询', 6503, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:query', '#', 103, 1, now(), 'button'),
  (8110, '新增', 6503, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:add', '#', 103, 1, now(), 'button'),
  (8111, '编辑', 6503, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:edit', '#', 103, 1, now(), 'button'),
  (8112, '删除', 6503, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:remove', '#', 103, 1, now(), 'button'),
  (8113, '查询', 6504, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:query', '#', 103, 1, now(), 'button'),
  (8114, '新增', 6504, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:add', '#', 103, 1, now(), 'button'),
  (8115, '编辑', 6504, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:edit', '#', 103, 1, now(), 'button'),
  (8116, '删除', 6504, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'sop:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6500), (1,6501), (1,6502), (1,6503), (1,6504), (1,8101), (1,8102), (1,8103), (1,8104), (1,8105), (1,8106), (1,8107), (1,8108), (1,8109), (1,8110), (1,8111), (1,8112), (1,8113), (1,8114), (1,8115), (1,8116), (6,6500), (6,6501), (6,6502), (6,6503), (6,6504), (6,8101), (6,8102), (6,8103), (6,8104), (6,8105), (6,8106), (6,8107), (6,8108), (6,8109), (6,8110), (6,8111), (6,8112), (6,8113), (6,8114), (6,8115), (6,8116)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6500','zh-CN','SOP 文档'),('menu','6500','en-US','SOP Documents'),('menu','6500','pt-BR','SOP Documents'),('menu','6500','fr-FR','SOP Documents'),('menu','6500','ur-PK','SOP دستاویزات'),('menu','6500','bn-BD','SOP Documents'),
  ('menu','6501','zh-CN','SOP文档'),('menu','6501','en-US','SOP Documents'),('menu','6501','pt-BR','SOP Documents'),('menu','6501','fr-FR','SOP Documents'),('menu','6501','ur-PK','SOP دستاویزات'),('menu','6501','bn-BD','SOP Documents'),
  ('table','sop_document','zh-CN','SOP文档'),('table','sop_document','en-US','SOP Documents'),('table','sop_document','pt-BR','SOP Documents'),('table','sop_document','fr-FR','SOP Documents'),('table','sop_document','ur-PK','SOP دستاویزات'),('table','sop_document','bn-BD','SOP Documents'),
  ('menu','6502','zh-CN','SOP工艺绑定'),('menu','6502','en-US','SOP Process Binding'),('menu','6502','pt-BR','SOP Process Binding'),('menu','6502','fr-FR','SOP Process Binding'),('menu','6502','ur-PK','SOP Process Binding'),('menu','6502','bn-BD','SOP Process Binding'),
  ('table','sop_process_binding','zh-CN','SOP工艺绑定'),('table','sop_process_binding','en-US','SOP Process Binding'),('table','sop_process_binding','pt-BR','SOP Process Binding'),('table','sop_process_binding','fr-FR','SOP Process Binding'),('table','sop_process_binding','ur-PK','SOP Process Binding'),('table','sop_process_binding','bn-BD','SOP Process Binding'),
  ('menu','6503','zh-CN','SOP版本'),('menu','6503','en-US','SOP Version'),('menu','6503','pt-BR','SOP Version'),('menu','6503','fr-FR','SOP Version'),('menu','6503','ur-PK','SOP Version'),('menu','6503','bn-BD','SOP Version'),
  ('table','sop_version','zh-CN','SOP版本'),('table','sop_version','en-US','SOP Version'),('table','sop_version','pt-BR','SOP Version'),('table','sop_version','fr-FR','SOP Version'),('table','sop_version','ur-PK','SOP Version'),('table','sop_version','bn-BD','SOP Version'),
  ('menu','6504','zh-CN','SOP查看日志'),('menu','6504','en-US','SOP View Log'),('menu','6504','pt-BR','SOP View Log'),('menu','6504','fr-FR','SOP View Log'),('menu','6504','ur-PK','SOP View Log'),('menu','6504','bn-BD','SOP View Log'),
  ('table','sop_view_log','zh-CN','SOP查看日志'),('table','sop_view_log','en-US','SOP View Log'),('table','sop_view_log','pt-BR','SOP View Log'),('table','sop_view_log','fr-FR','SOP View Log'),('table','sop_view_log','ur-PK','SOP View Log'),('table','sop_view_log','bn-BD','SOP View Log')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
