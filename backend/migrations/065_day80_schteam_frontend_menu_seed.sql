-- 065: Day 80 / Batch SCH-B —— 排班班组人员目录（1 目录 + 8 个真实表页面 + 32 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6000, '排班班组人员', 0, 113, '/sch-team', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'schteam'),
  (6001, '排班班次', 6000, 1, '/sch-team/shift', 'generic/sch_shift', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6002, '排班补充申请', 6000, 2, '/sch-team/supplement-apply', 'generic/sch_supplement_apply', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6003, '排班班组', 6000, 3, '/sch-team/team', 'generic/sch_team', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6004, '排班班组成员', 6000, 4, '/sch-team/team-member', 'generic/sch_team_member', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6005, '排班班组排程', 6000, 5, '/sch-team/team-schedule', 'generic/sch_team_schedule', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6006, '排班员工', 6000, 6, '/sch-team/worker', 'generic/sch_worker', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6007, '排班员工证书', 6000, 7, '/sch-team/worker-certificate', 'generic/sch_worker_certificate', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam'),
  (6008, '排班员工技能', 6000, 8, '/sch-team/worker-skill', 'generic/sch_worker_skill', NULL, 1, 0, 'C', '0', '0', 'schteam:table:list', 'system', 103, 1, now(), 'schteam')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7601, '查询', 6001, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7602, '新增', 6001, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7603, '编辑', 6001, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7604, '删除', 6001, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7605, '查询', 6002, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7606, '新增', 6002, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7607, '编辑', 6002, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7608, '删除', 6002, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7609, '查询', 6003, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7610, '新增', 6003, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7611, '编辑', 6003, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7612, '删除', 6003, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7613, '查询', 6004, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7614, '新增', 6004, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7615, '编辑', 6004, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7616, '删除', 6004, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7617, '查询', 6005, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7618, '新增', 6005, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7619, '编辑', 6005, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7620, '删除', 6005, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7621, '查询', 6006, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7622, '新增', 6006, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7623, '编辑', 6006, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7624, '删除', 6006, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7625, '查询', 6007, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7626, '新增', 6007, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7627, '编辑', 6007, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7628, '删除', 6007, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button'),
  (7629, '查询', 6008, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:query', '#', 103, 1, now(), 'button'),
  (7630, '新增', 6008, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:add', '#', 103, 1, now(), 'button'),
  (7631, '编辑', 6008, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:edit', '#', 103, 1, now(), 'button'),
  (7632, '删除', 6008, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'schteam:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6000), (1,6001), (1,6002), (1,6003), (1,6004), (1,6005), (1,6006), (1,6007), (1,6008), (1,7601), (1,7602), (1,7603), (1,7604), (1,7605), (1,7606), (1,7607), (1,7608), (1,7609), (1,7610), (1,7611), (1,7612), (1,7613), (1,7614), (1,7615), (1,7616), (1,7617), (1,7618), (1,7619), (1,7620), (1,7621), (1,7622), (1,7623), (1,7624), (1,7625), (1,7626), (1,7627), (1,7628), (1,7629), (1,7630), (1,7631), (1,7632), (6,6000), (6,6001), (6,6002), (6,6003), (6,6004), (6,6005), (6,6006), (6,6007), (6,6008), (6,7601), (6,7602), (6,7603), (6,7604), (6,7605), (6,7606), (6,7607), (6,7608), (6,7609), (6,7610), (6,7611), (6,7612), (6,7613), (6,7614), (6,7615), (6,7616), (6,7617), (6,7618), (6,7619), (6,7620), (6,7621), (6,7622), (6,7623), (6,7624), (6,7625), (6,7626), (6,7627), (6,7628), (6,7629), (6,7630), (6,7631), (6,7632)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6000','zh-CN','排班班组人员'),('menu','6000','en-US','Teams & Workers'),('menu','6000','pt-BR','Teams & Workers'),('menu','6000','fr-FR','Teams & Workers'),('menu','6000','ur-PK','ٹیمیں اور کارکن'),('menu','6000','bn-BD','Teams & Workers'),
  ('menu','6001','zh-CN','排班班次'),('menu','6001','en-US','Shifts'),('menu','6001','pt-BR','Shifts'),('menu','6001','fr-FR','Shifts'),('menu','6001','ur-PK','شفٹس'),('menu','6001','bn-BD','Shifts'),
  ('table','sch_shift','zh-CN','排班班次'),('table','sch_shift','en-US','Shifts'),('table','sch_shift','pt-BR','Shifts'),('table','sch_shift','fr-FR','Shifts'),('table','sch_shift','ur-PK','شفٹس'),('table','sch_shift','bn-BD','Shifts'),
  ('menu','6002','zh-CN','排班补充申请'),('menu','6002','en-US','SCH Supplement Apply'),('menu','6002','pt-BR','SCH Supplement Apply'),('menu','6002','fr-FR','SCH Supplement Apply'),('menu','6002','ur-PK','SCH Supplement Apply'),('menu','6002','bn-BD','SCH Supplement Apply'),
  ('table','sch_supplement_apply','zh-CN','排班补充申请'),('table','sch_supplement_apply','en-US','SCH Supplement Apply'),('table','sch_supplement_apply','pt-BR','SCH Supplement Apply'),('table','sch_supplement_apply','fr-FR','SCH Supplement Apply'),('table','sch_supplement_apply','ur-PK','SCH Supplement Apply'),('table','sch_supplement_apply','bn-BD','SCH Supplement Apply'),
  ('menu','6003','zh-CN','排班班组'),('menu','6003','en-US','SCH Team'),('menu','6003','pt-BR','SCH Team'),('menu','6003','fr-FR','SCH Team'),('menu','6003','ur-PK','SCH Team'),('menu','6003','bn-BD','SCH Team'),
  ('table','sch_team','zh-CN','排班班组'),('table','sch_team','en-US','SCH Team'),('table','sch_team','pt-BR','SCH Team'),('table','sch_team','fr-FR','SCH Team'),('table','sch_team','ur-PK','SCH Team'),('table','sch_team','bn-BD','SCH Team'),
  ('menu','6004','zh-CN','排班班组成员'),('menu','6004','en-US','SCH Team Member'),('menu','6004','pt-BR','SCH Team Member'),('menu','6004','fr-FR','SCH Team Member'),('menu','6004','ur-PK','SCH Team Member'),('menu','6004','bn-BD','SCH Team Member'),
  ('table','sch_team_member','zh-CN','排班班组成员'),('table','sch_team_member','en-US','SCH Team Member'),('table','sch_team_member','pt-BR','SCH Team Member'),('table','sch_team_member','fr-FR','SCH Team Member'),('table','sch_team_member','ur-PK','SCH Team Member'),('table','sch_team_member','bn-BD','SCH Team Member'),
  ('menu','6005','zh-CN','排班班组排程'),('menu','6005','en-US','SCH Team Schedule'),('menu','6005','pt-BR','SCH Team Schedule'),('menu','6005','fr-FR','SCH Team Schedule'),('menu','6005','ur-PK','SCH Team Schedule'),('menu','6005','bn-BD','SCH Team Schedule'),
  ('table','sch_team_schedule','zh-CN','排班班组排程'),('table','sch_team_schedule','en-US','SCH Team Schedule'),('table','sch_team_schedule','pt-BR','SCH Team Schedule'),('table','sch_team_schedule','fr-FR','SCH Team Schedule'),('table','sch_team_schedule','ur-PK','SCH Team Schedule'),('table','sch_team_schedule','bn-BD','SCH Team Schedule'),
  ('menu','6006','zh-CN','排班员工'),('menu','6006','en-US','SCH Worker'),('menu','6006','pt-BR','SCH Worker'),('menu','6006','fr-FR','SCH Worker'),('menu','6006','ur-PK','SCH Worker'),('menu','6006','bn-BD','SCH Worker'),
  ('table','sch_worker','zh-CN','排班员工'),('table','sch_worker','en-US','SCH Worker'),('table','sch_worker','pt-BR','SCH Worker'),('table','sch_worker','fr-FR','SCH Worker'),('table','sch_worker','ur-PK','SCH Worker'),('table','sch_worker','bn-BD','SCH Worker'),
  ('menu','6007','zh-CN','排班员工证书'),('menu','6007','en-US','SCH Worker Certificate'),('menu','6007','pt-BR','SCH Worker Certificate'),('menu','6007','fr-FR','SCH Worker Certificate'),('menu','6007','ur-PK','SCH Worker Certificate'),('menu','6007','bn-BD','SCH Worker Certificate'),
  ('table','sch_worker_certificate','zh-CN','排班员工证书'),('table','sch_worker_certificate','en-US','SCH Worker Certificate'),('table','sch_worker_certificate','pt-BR','SCH Worker Certificate'),('table','sch_worker_certificate','fr-FR','SCH Worker Certificate'),('table','sch_worker_certificate','ur-PK','SCH Worker Certificate'),('table','sch_worker_certificate','bn-BD','SCH Worker Certificate'),
  ('menu','6008','zh-CN','排班员工技能'),('menu','6008','en-US','SCH Worker Skill'),('menu','6008','pt-BR','SCH Worker Skill'),('menu','6008','fr-FR','SCH Worker Skill'),('menu','6008','ur-PK','SCH Worker Skill'),('menu','6008','bn-BD','SCH Worker Skill'),
  ('table','sch_worker_skill','zh-CN','排班员工技能'),('table','sch_worker_skill','en-US','SCH Worker Skill'),('table','sch_worker_skill','pt-BR','SCH Worker Skill'),('table','sch_worker_skill','fr-FR','SCH Worker Skill'),('table','sch_worker_skill','ur-PK','SCH Worker Skill'),('table','sch_worker_skill','bn-BD','SCH Worker Skill')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
