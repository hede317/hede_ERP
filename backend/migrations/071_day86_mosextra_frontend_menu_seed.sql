-- 071: Day 86 / Batch MES-EQ —— 制造设备补充目录（1 目录 + 4 个真实表页面 + 16 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6600, '制造设备补充', 0, 119, '/mes-eq-extra', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'mosextra'),
  (6601, 'MESIoT动作', 6600, 1, '/mes-eq-extra/iot-action', 'generic/mes_iot_action', NULL, 1, 0, 'C', '0', '0', 'mosextra:table:list', 'system', 103, 1, now(), 'mosextra'),
  (6602, 'MES追溯修复明细', 6600, 2, '/mes-eq-extra/trace-repair-item', 'generic/mes_trace_repair_item', NULL, 1, 0, 'C', '0', '0', 'mosextra:table:list', 'system', 103, 1, now(), 'mosextra'),
  (6603, '设备IoT绑定守卫', 6600, 3, '/mes-eq-extra/iot-binding-guard', 'generic/eq_iot_binding_guard', NULL, 1, 0, 'C', '0', '0', 'mosextra:table:list', 'system', 103, 1, now(), 'mosextra'),
  (6604, '设备IoT绑定任务', 6600, 4, '/mes-eq-extra/iot-binding-task', 'generic/eq_iot_binding_task', NULL, 1, 0, 'C', '0', '0', 'mosextra:table:list', 'system', 103, 1, now(), 'mosextra')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8201, '查询', 6601, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:query', '#', 103, 1, now(), 'button'),
  (8202, '新增', 6601, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:add', '#', 103, 1, now(), 'button'),
  (8203, '编辑', 6601, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:edit', '#', 103, 1, now(), 'button'),
  (8204, '删除', 6601, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:remove', '#', 103, 1, now(), 'button'),
  (8205, '查询', 6602, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:query', '#', 103, 1, now(), 'button'),
  (8206, '新增', 6602, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:add', '#', 103, 1, now(), 'button'),
  (8207, '编辑', 6602, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:edit', '#', 103, 1, now(), 'button'),
  (8208, '删除', 6602, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:remove', '#', 103, 1, now(), 'button'),
  (8209, '查询', 6603, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:query', '#', 103, 1, now(), 'button'),
  (8210, '新增', 6603, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:add', '#', 103, 1, now(), 'button'),
  (8211, '编辑', 6603, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:edit', '#', 103, 1, now(), 'button'),
  (8212, '删除', 6603, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:remove', '#', 103, 1, now(), 'button'),
  (8213, '查询', 6604, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:query', '#', 103, 1, now(), 'button'),
  (8214, '新增', 6604, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:add', '#', 103, 1, now(), 'button'),
  (8215, '编辑', 6604, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:edit', '#', 103, 1, now(), 'button'),
  (8216, '删除', 6604, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'mosextra:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6600), (1,6601), (1,6602), (1,6603), (1,6604), (1,8201), (1,8202), (1,8203), (1,8204), (1,8205), (1,8206), (1,8207), (1,8208), (1,8209), (1,8210), (1,8211), (1,8212), (1,8213), (1,8214), (1,8215), (1,8216), (6,6600), (6,6601), (6,6602), (6,6603), (6,6604), (6,8201), (6,8202), (6,8203), (6,8204), (6,8205), (6,8206), (6,8207), (6,8208), (6,8209), (6,8210), (6,8211), (6,8212), (6,8213), (6,8214), (6,8215), (6,8216)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6600','zh-CN','制造设备补充'),('menu','6600','en-US','MES & Equipment Extra'),('menu','6600','pt-BR','MES & Equipment Extra'),('menu','6600','fr-FR','MES & Equipment Extra'),('menu','6600','ur-PK','MES اور آلات اضافی'),('menu','6600','bn-BD','MES & Equipment Extra'),
  ('menu','6601','zh-CN','MESIoT动作'),('menu','6601','en-US','MES IoT Actions'),('menu','6601','pt-BR','MES IoT Actions'),('menu','6601','fr-FR','MES IoT Actions'),('menu','6601','ur-PK','MES IoT ایکشنز'),('menu','6601','bn-BD','MES IoT Actions'),
  ('table','mes_iot_action','zh-CN','MESIoT动作'),('table','mes_iot_action','en-US','MES IoT Actions'),('table','mes_iot_action','pt-BR','MES IoT Actions'),('table','mes_iot_action','fr-FR','MES IoT Actions'),('table','mes_iot_action','ur-PK','MES IoT ایکشنز'),('table','mes_iot_action','bn-BD','MES IoT Actions'),
  ('menu','6602','zh-CN','MES追溯修复明细'),('menu','6602','en-US','MES Trace Repair Item'),('menu','6602','pt-BR','MES Trace Repair Item'),('menu','6602','fr-FR','MES Trace Repair Item'),('menu','6602','ur-PK','MES Trace Repair Item'),('menu','6602','bn-BD','MES Trace Repair Item'),
  ('table','mes_trace_repair_item','zh-CN','MES追溯修复明细'),('table','mes_trace_repair_item','en-US','MES Trace Repair Item'),('table','mes_trace_repair_item','pt-BR','MES Trace Repair Item'),('table','mes_trace_repair_item','fr-FR','MES Trace Repair Item'),('table','mes_trace_repair_item','ur-PK','MES Trace Repair Item'),('table','mes_trace_repair_item','bn-BD','MES Trace Repair Item'),
  ('menu','6603','zh-CN','设备IoT绑定守卫'),('menu','6603','en-US','EQ IOT Binding Guard'),('menu','6603','pt-BR','EQ IOT Binding Guard'),('menu','6603','fr-FR','EQ IOT Binding Guard'),('menu','6603','ur-PK','EQ IOT Binding Guard'),('menu','6603','bn-BD','EQ IOT Binding Guard'),
  ('table','eq_iot_binding_guard','zh-CN','设备IoT绑定守卫'),('table','eq_iot_binding_guard','en-US','EQ IOT Binding Guard'),('table','eq_iot_binding_guard','pt-BR','EQ IOT Binding Guard'),('table','eq_iot_binding_guard','fr-FR','EQ IOT Binding Guard'),('table','eq_iot_binding_guard','ur-PK','EQ IOT Binding Guard'),('table','eq_iot_binding_guard','bn-BD','EQ IOT Binding Guard'),
  ('menu','6604','zh-CN','设备IoT绑定任务'),('menu','6604','en-US','EQ IOT Binding Task'),('menu','6604','pt-BR','EQ IOT Binding Task'),('menu','6604','fr-FR','EQ IOT Binding Task'),('menu','6604','ur-PK','EQ IOT Binding Task'),('menu','6604','bn-BD','EQ IOT Binding Task'),
  ('table','eq_iot_binding_task','zh-CN','设备IoT绑定任务'),('table','eq_iot_binding_task','en-US','EQ IOT Binding Task'),('table','eq_iot_binding_task','pt-BR','EQ IOT Binding Task'),('table','eq_iot_binding_task','fr-FR','EQ IOT Binding Task'),('table','eq_iot_binding_task','ur-PK','EQ IOT Binding Task'),('table','eq_iot_binding_task','bn-BD','EQ IOT Binding Task')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
