-- 074: Day 89 / Batch GEN —— 代码生成目录（1 目录 + 3 个真实表页面 + 12 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6900, '代码生成', 0, 122, '/codegen', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'codegen'),
  (6901, '代码生成表', 6900, 1, '/codegen/table', 'generic/gen_table', NULL, 1, 0, 'C', '0', '0', 'codegen:table:list', 'system', 103, 1, now(), 'codegen'),
  (6902, '代码生成表列', 6900, 2, '/codegen/table-column', 'generic/gen_table_column', NULL, 1, 0, 'C', '0', '0', 'codegen:table:list', 'system', 103, 1, now(), 'codegen'),
  (6903, '代码生成表设计历史', 6900, 3, '/codegen/table-design-history', 'generic/gen_table_design_history', NULL, 1, 0, 'C', '0', '0', 'codegen:table:list', 'system', 103, 1, now(), 'codegen')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8501, '查询', 6901, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:query', '#', 103, 1, now(), 'button'),
  (8502, '新增', 6901, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:add', '#', 103, 1, now(), 'button'),
  (8503, '编辑', 6901, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:edit', '#', 103, 1, now(), 'button'),
  (8504, '删除', 6901, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:remove', '#', 103, 1, now(), 'button'),
  (8505, '查询', 6902, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:query', '#', 103, 1, now(), 'button'),
  (8506, '新增', 6902, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:add', '#', 103, 1, now(), 'button'),
  (8507, '编辑', 6902, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:edit', '#', 103, 1, now(), 'button'),
  (8508, '删除', 6902, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:remove', '#', 103, 1, now(), 'button'),
  (8509, '查询', 6903, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:query', '#', 103, 1, now(), 'button'),
  (8510, '新增', 6903, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:add', '#', 103, 1, now(), 'button'),
  (8511, '编辑', 6903, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:edit', '#', 103, 1, now(), 'button'),
  (8512, '删除', 6903, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'codegen:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6900), (1,6901), (1,6902), (1,6903), (1,8501), (1,8502), (1,8503), (1,8504), (1,8505), (1,8506), (1,8507), (1,8508), (1,8509), (1,8510), (1,8511), (1,8512), (6,6900), (6,6901), (6,6902), (6,6903), (6,8501), (6,8502), (6,8503), (6,8504), (6,8505), (6,8506), (6,8507), (6,8508), (6,8509), (6,8510), (6,8511), (6,8512)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6900','zh-CN','代码生成'),('menu','6900','en-US','Code Generator'),('menu','6900','pt-BR','Code Generator'),('menu','6900','fr-FR','Code Generator'),('menu','6900','ur-PK','کوڈ جنریٹر'),('menu','6900','bn-BD','Code Generator'),
  ('menu','6901','zh-CN','代码生成表'),('menu','6901','en-US','Codegen Tables'),('menu','6901','pt-BR','Codegen Tables'),('menu','6901','fr-FR','Codegen Tables'),('menu','6901','ur-PK','کورڈ جنریشن ٹیبلز'),('menu','6901','bn-BD','Codegen Tables'),
  ('table','gen_table','zh-CN','代码生成表'),('table','gen_table','en-US','Codegen Tables'),('table','gen_table','pt-BR','Codegen Tables'),('table','gen_table','fr-FR','Codegen Tables'),('table','gen_table','ur-PK','کورڈ جنریشن ٹیبلز'),('table','gen_table','bn-BD','Codegen Tables'),
  ('menu','6902','zh-CN','代码生成表列'),('menu','6902','en-US','GEN Table Column'),('menu','6902','pt-BR','GEN Table Column'),('menu','6902','fr-FR','GEN Table Column'),('menu','6902','ur-PK','GEN Table Column'),('menu','6902','bn-BD','GEN Table Column'),
  ('table','gen_table_column','zh-CN','代码生成表列'),('table','gen_table_column','en-US','GEN Table Column'),('table','gen_table_column','pt-BR','GEN Table Column'),('table','gen_table_column','fr-FR','GEN Table Column'),('table','gen_table_column','ur-PK','GEN Table Column'),('table','gen_table_column','bn-BD','GEN Table Column'),
  ('menu','6903','zh-CN','代码生成表设计历史'),('menu','6903','en-US','GEN Table Design History'),('menu','6903','pt-BR','GEN Table Design History'),('menu','6903','fr-FR','GEN Table Design History'),('menu','6903','ur-PK','GEN Table Design History'),('menu','6903','bn-BD','GEN Table Design History'),
  ('table','gen_table_design_history','zh-CN','代码生成表设计历史'),('table','gen_table_design_history','en-US','GEN Table Design History'),('table','gen_table_design_history','pt-BR','GEN Table Design History'),('table','gen_table_design_history','fr-FR','GEN Table Design History'),('table','gen_table_design_history','ur-PK','GEN Table Design History'),('table','gen_table_design_history','bn-BD','GEN Table Design History')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
