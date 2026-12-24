-- 064: Day 79 / Batch SCH-A —— 排班考勤目录（1 目录 + 8 个真实表页面 + 32 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5900, '排班考勤', 0, 112, '/sch-attendance', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'schatt'),
  (5901, '排班考勤', 5900, 1, '/sch-attendance/attendance', 'generic/sch_attendance', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5902, '排班员工排程', 5900, 2, '/sch-attendance/employee-schedule', 'generic/sch_employee_schedule', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5903, '排班节假日', 5900, 3, '/sch-attendance/holiday', 'generic/sch_holiday', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5904, '排班请假申请', 5900, 4, '/sch-attendance/leave-apply', 'generic/sch_leave_apply', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5905, '排班外勤打卡', 5900, 5, '/sch-attendance/outdoor-punch', 'generic/sch_outdoor_punch', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5906, '排班计划', 5900, 6, '/sch-attendance/plan', 'generic/sch_plan', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5907, '排班计划班组', 5900, 7, '/sch-attendance/plan-team', 'generic/sch_plan_team', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt'),
  (5908, '排班打卡规则', 5900, 8, '/sch-attendance/punch-rule', 'generic/sch_punch_rule', NULL, 1, 0, 'C', '0', '0', 'schatt:table:list', 'system', 103, 1, now(), 'schatt')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7501, '查询', 5901, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7502, '新增', 5901, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7503, '编辑', 5901, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7504, '删除', 5901, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7505, '查询', 5902, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7506, '新增', 5902, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7507, '编辑', 5902, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7508, '删除', 5902, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7509, '查询', 5903, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7510, '新增', 5903, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7511, '编辑', 5903, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7512, '删除', 5903, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7513, '查询', 5904, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7514, '新增', 5904, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7515, '编辑', 5904, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7516, '删除', 5904, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7517, '查询', 5905, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7518, '新增', 5905, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7519, '编辑', 5905, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7520, '删除', 5905, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7521, '查询', 5906, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7522, '新增', 5906, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7523, '编辑', 5906, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7524, '删除', 5906, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7525, '查询', 5907, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7526, '新增', 5907, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7527, '编辑', 5907, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7528, '删除', 5907, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button'),
  (7529, '查询', 5908, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:query', '#', 103, 1, now(), 'button'),
  (7530, '新增', 5908, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:add', '#', 103, 1, now(), 'button'),
  (7531, '编辑', 5908, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:edit', '#', 103, 1, now(), 'button'),
  (7532, '删除', 5908, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schatt:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5900), (1,5901), (1,5902), (1,5903), (1,5904), (1,5905), (1,5906), (1,5907), (1,5908), (1,7501), (1,7502), (1,7503), (1,7504), (1,7505), (1,7506), (1,7507), (1,7508), (1,7509), (1,7510), (1,7511), (1,7512), (1,7513), (1,7514), (1,7515), (1,7516), (1,7517), (1,7518), (1,7519), (1,7520), (1,7521), (1,7522), (1,7523), (1,7524), (1,7525), (1,7526), (1,7527), (1,7528), (1,7529), (1,7530), (1,7531), (1,7532), (6,5900), (6,5901), (6,5902), (6,5903), (6,5904), (6,5905), (6,5906), (6,5907), (6,5908), (6,7501), (6,7502), (6,7503), (6,7504), (6,7505), (6,7506), (6,7507), (6,7508), (6,7509), (6,7510), (6,7511), (6,7512), (6,7513), (6,7514), (6,7515), (6,7516), (6,7517), (6,7518), (6,7519), (6,7520), (6,7521), (6,7522), (6,7523), (6,7524), (6,7525), (6,7526), (6,7527), (6,7528), (6,7529), (6,7530), (6,7531), (6,7532)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5900','zh-CN','排班考勤'),('menu','5900','en-US','Attendance & Scheduling'),('menu','5900','pt-BR','Attendance & Scheduling'),('menu','5900','fr-FR','Attendance & Scheduling'),('menu','5900','ur-PK','حاضری اور شیڈول'),('menu','5900','bn-BD','Attendance & Scheduling'),
  ('menu','5901','zh-CN','排班考勤'),('menu','5901','en-US','Attendance Records'),('menu','5901','pt-BR','Attendance Records'),('menu','5901','fr-FR','Attendance Records'),('menu','5901','ur-PK','حاضری ریکارڈز'),('menu','5901','bn-BD','Attendance Records'),
  ('table','sch_attendance','zh-CN','排班考勤'),('table','sch_attendance','en-US','Attendance Records'),('table','sch_attendance','pt-BR','Attendance Records'),('table','sch_attendance','fr-FR','Attendance Records'),('table','sch_attendance','ur-PK','حاضری ریکارڈز'),('table','sch_attendance','bn-BD','Attendance Records'),
  ('menu','5902','zh-CN','排班员工排程'),('menu','5902','en-US','SCH Employee Schedule'),('menu','5902','pt-BR','SCH Employee Schedule'),('menu','5902','fr-FR','SCH Employee Schedule'),('menu','5902','ur-PK','SCH Employee Schedule'),('menu','5902','bn-BD','SCH Employee Schedule'),
  ('table','sch_employee_schedule','zh-CN','排班员工排程'),('table','sch_employee_schedule','en-US','SCH Employee Schedule'),('table','sch_employee_schedule','pt-BR','SCH Employee Schedule'),('table','sch_employee_schedule','fr-FR','SCH Employee Schedule'),('table','sch_employee_schedule','ur-PK','SCH Employee Schedule'),('table','sch_employee_schedule','bn-BD','SCH Employee Schedule'),
  ('menu','5903','zh-CN','排班节假日'),('menu','5903','en-US','SCH Holiday'),('menu','5903','pt-BR','SCH Holiday'),('menu','5903','fr-FR','SCH Holiday'),('menu','5903','ur-PK','SCH Holiday'),('menu','5903','bn-BD','SCH Holiday'),
  ('table','sch_holiday','zh-CN','排班节假日'),('table','sch_holiday','en-US','SCH Holiday'),('table','sch_holiday','pt-BR','SCH Holiday'),('table','sch_holiday','fr-FR','SCH Holiday'),('table','sch_holiday','ur-PK','SCH Holiday'),('table','sch_holiday','bn-BD','SCH Holiday'),
  ('menu','5904','zh-CN','排班请假申请'),('menu','5904','en-US','SCH Leave Apply'),('menu','5904','pt-BR','SCH Leave Apply'),('menu','5904','fr-FR','SCH Leave Apply'),('menu','5904','ur-PK','SCH Leave Apply'),('menu','5904','bn-BD','SCH Leave Apply'),
  ('table','sch_leave_apply','zh-CN','排班请假申请'),('table','sch_leave_apply','en-US','SCH Leave Apply'),('table','sch_leave_apply','pt-BR','SCH Leave Apply'),('table','sch_leave_apply','fr-FR','SCH Leave Apply'),('table','sch_leave_apply','ur-PK','SCH Leave Apply'),('table','sch_leave_apply','bn-BD','SCH Leave Apply'),
  ('menu','5905','zh-CN','排班外勤打卡'),('menu','5905','en-US','SCH Outdoor Punch'),('menu','5905','pt-BR','SCH Outdoor Punch'),('menu','5905','fr-FR','SCH Outdoor Punch'),('menu','5905','ur-PK','SCH Outdoor Punch'),('menu','5905','bn-BD','SCH Outdoor Punch'),
  ('table','sch_outdoor_punch','zh-CN','排班外勤打卡'),('table','sch_outdoor_punch','en-US','SCH Outdoor Punch'),('table','sch_outdoor_punch','pt-BR','SCH Outdoor Punch'),('table','sch_outdoor_punch','fr-FR','SCH Outdoor Punch'),('table','sch_outdoor_punch','ur-PK','SCH Outdoor Punch'),('table','sch_outdoor_punch','bn-BD','SCH Outdoor Punch'),
  ('menu','5906','zh-CN','排班计划'),('menu','5906','en-US','SCH Plan'),('menu','5906','pt-BR','SCH Plan'),('menu','5906','fr-FR','SCH Plan'),('menu','5906','ur-PK','SCH Plan'),('menu','5906','bn-BD','SCH Plan'),
  ('table','sch_plan','zh-CN','排班计划'),('table','sch_plan','en-US','SCH Plan'),('table','sch_plan','pt-BR','SCH Plan'),('table','sch_plan','fr-FR','SCH Plan'),('table','sch_plan','ur-PK','SCH Plan'),('table','sch_plan','bn-BD','SCH Plan'),
  ('menu','5907','zh-CN','排班计划班组'),('menu','5907','en-US','SCH Plan Team'),('menu','5907','pt-BR','SCH Plan Team'),('menu','5907','fr-FR','SCH Plan Team'),('menu','5907','ur-PK','SCH Plan Team'),('menu','5907','bn-BD','SCH Plan Team'),
  ('table','sch_plan_team','zh-CN','排班计划班组'),('table','sch_plan_team','en-US','SCH Plan Team'),('table','sch_plan_team','pt-BR','SCH Plan Team'),('table','sch_plan_team','fr-FR','SCH Plan Team'),('table','sch_plan_team','ur-PK','SCH Plan Team'),('table','sch_plan_team','bn-BD','SCH Plan Team'),
  ('menu','5908','zh-CN','排班打卡规则'),('menu','5908','en-US','SCH Punch Rule'),('menu','5908','pt-BR','SCH Punch Rule'),('menu','5908','fr-FR','SCH Punch Rule'),('menu','5908','ur-PK','SCH Punch Rule'),('menu','5908','bn-BD','SCH Punch Rule'),
  ('table','sch_punch_rule','zh-CN','排班打卡规则'),('table','sch_punch_rule','en-US','SCH Punch Rule'),('table','sch_punch_rule','pt-BR','SCH Punch Rule'),('table','sch_punch_rule','fr-FR','SCH Punch Rule'),('table','sch_punch_rule','ur-PK','SCH Punch Rule'),('table','sch_punch_rule','bn-BD','SCH Punch Rule')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
