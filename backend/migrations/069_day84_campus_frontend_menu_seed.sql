-- 069: Day 84 / Batch CAMPUS —— 园区管理目录（1 目录 + 4 个真实表页面 + 16 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6400, '园区管理', 0, 117, '/campus', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'campus'),
  (6401, '园区审计', 6400, 1, '/campus/audit', 'generic/campus_audit', NULL, 1, 0, 'C', '0', '0', 'campus:table:list', 'system', 103, 1, now(), 'campus'),
  (6402, '园区绑定', 6400, 2, '/campus/binding', 'generic/campus_binding', NULL, 1, 0, 'C', '0', '0', 'campus:table:list', 'system', 103, 1, now(), 'campus'),
  (6403, '园区节点', 6400, 3, '/campus/node', 'generic/campus_node', NULL, 1, 0, 'C', '0', '0', 'campus:table:list', 'system', 103, 1, now(), 'campus'),
  (6404, '园区场景', 6400, 4, '/campus/scene', 'generic/campus_scene', NULL, 1, 0, 'C', '0', '0', 'campus:table:list', 'system', 103, 1, now(), 'campus')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8001, '查询', 6401, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:query', '#', 103, 1, now(), 'button'),
  (8002, '新增', 6401, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:add', '#', 103, 1, now(), 'button'),
  (8003, '编辑', 6401, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:edit', '#', 103, 1, now(), 'button'),
  (8004, '删除', 6401, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:remove', '#', 103, 1, now(), 'button'),
  (8005, '查询', 6402, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:query', '#', 103, 1, now(), 'button'),
  (8006, '新增', 6402, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:add', '#', 103, 1, now(), 'button'),
  (8007, '编辑', 6402, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:edit', '#', 103, 1, now(), 'button'),
  (8008, '删除', 6402, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:remove', '#', 103, 1, now(), 'button'),
  (8009, '查询', 6403, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:query', '#', 103, 1, now(), 'button'),
  (8010, '新增', 6403, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:add', '#', 103, 1, now(), 'button'),
  (8011, '编辑', 6403, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:edit', '#', 103, 1, now(), 'button'),
  (8012, '删除', 6403, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:remove', '#', 103, 1, now(), 'button'),
  (8013, '查询', 6404, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:query', '#', 103, 1, now(), 'button'),
  (8014, '新增', 6404, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:add', '#', 103, 1, now(), 'button'),
  (8015, '编辑', 6404, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:edit', '#', 103, 1, now(), 'button'),
  (8016, '删除', 6404, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'campus:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6400), (1,6401), (1,6402), (1,6403), (1,6404), (1,8001), (1,8002), (1,8003), (1,8004), (1,8005), (1,8006), (1,8007), (1,8008), (1,8009), (1,8010), (1,8011), (1,8012), (1,8013), (1,8014), (1,8015), (1,8016), (6,6400), (6,6401), (6,6402), (6,6403), (6,6404), (6,8001), (6,8002), (6,8003), (6,8004), (6,8005), (6,8006), (6,8007), (6,8008), (6,8009), (6,8010), (6,8011), (6,8012), (6,8013), (6,8014), (6,8015), (6,8016)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6400','zh-CN','园区管理'),('menu','6400','en-US','Campus Management'),('menu','6400','pt-BR','Campus Management'),('menu','6400','fr-FR','Campus Management'),('menu','6400','ur-PK','کیمپس مینجمنٹ'),('menu','6400','bn-BD','Campus Management'),
  ('menu','6401','zh-CN','园区审计'),('menu','6401','en-US','Campus Audits'),('menu','6401','pt-BR','Campus Audits'),('menu','6401','fr-FR','Campus Audits'),('menu','6401','ur-PK','کیمپس آڈٹ'),('menu','6401','bn-BD','Campus Audits'),
  ('table','campus_audit','zh-CN','园区审计'),('table','campus_audit','en-US','Campus Audits'),('table','campus_audit','pt-BR','Campus Audits'),('table','campus_audit','fr-FR','Campus Audits'),('table','campus_audit','ur-PK','کیمپس آڈٹ'),('table','campus_audit','bn-BD','Campus Audits'),
  ('menu','6402','zh-CN','园区绑定'),('menu','6402','en-US','CAMPUS Binding'),('menu','6402','pt-BR','CAMPUS Binding'),('menu','6402','fr-FR','CAMPUS Binding'),('menu','6402','ur-PK','CAMPUS Binding'),('menu','6402','bn-BD','CAMPUS Binding'),
  ('table','campus_binding','zh-CN','园区绑定'),('table','campus_binding','en-US','CAMPUS Binding'),('table','campus_binding','pt-BR','CAMPUS Binding'),('table','campus_binding','fr-FR','CAMPUS Binding'),('table','campus_binding','ur-PK','CAMPUS Binding'),('table','campus_binding','bn-BD','CAMPUS Binding'),
  ('menu','6403','zh-CN','园区节点'),('menu','6403','en-US','CAMPUS Node'),('menu','6403','pt-BR','CAMPUS Node'),('menu','6403','fr-FR','CAMPUS Node'),('menu','6403','ur-PK','CAMPUS Node'),('menu','6403','bn-BD','CAMPUS Node'),
  ('table','campus_node','zh-CN','园区节点'),('table','campus_node','en-US','CAMPUS Node'),('table','campus_node','pt-BR','CAMPUS Node'),('table','campus_node','fr-FR','CAMPUS Node'),('table','campus_node','ur-PK','CAMPUS Node'),('table','campus_node','bn-BD','CAMPUS Node'),
  ('menu','6404','zh-CN','园区场景'),('menu','6404','en-US','CAMPUS Scene'),('menu','6404','pt-BR','CAMPUS Scene'),('menu','6404','fr-FR','CAMPUS Scene'),('menu','6404','ur-PK','CAMPUS Scene'),('menu','6404','bn-BD','CAMPUS Scene'),
  ('table','campus_scene','zh-CN','园区场景'),('table','campus_scene','en-US','CAMPUS Scene'),('table','campus_scene','pt-BR','CAMPUS Scene'),('table','campus_scene','fr-FR','CAMPUS Scene'),('table','campus_scene','ur-PK','CAMPUS Scene'),('table','campus_scene','bn-BD','CAMPUS Scene')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
