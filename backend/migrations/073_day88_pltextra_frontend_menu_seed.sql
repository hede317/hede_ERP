-- 073: Day 88 / Batch PLT —— 平台补充目录（1 目录 + 4 个真实表页面 + 16 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6800, '平台补充', 0, 121, '/platform-extra', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'pltextra'),
  (6801, '工作流部署表单', 6800, 1, '/platform-extra/deploy-form', 'generic/wf_deploy_form', NULL, 1, 0, 'C', '0', '0', 'pltextra:table:list', 'system', 103, 1, now(), 'pltextra'),
  (6802, '应用用户协议', 6800, 2, '/platform-extra/user-agreement', 'generic/app_user_agreement', NULL, 1, 0, 'C', '0', '0', 'pltextra:table:list', 'system', 103, 1, now(), 'pltextra'),
  (6803, '核心模块', 6800, 3, '/platform-extra/module', 'generic/core_module', NULL, 1, 0, 'C', '0', '0', 'pltextra:table:list', 'system', 103, 1, now(), 'pltextra'),
  (6804, '报表明细', 6800, 4, '/platform-extra/item', 'generic/report_item', NULL, 1, 0, 'C', '0', '0', 'pltextra:table:list', 'system', 103, 1, now(), 'pltextra')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8401, '查询', 6801, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:query', '#', 103, 1, now(), 'button'),
  (8402, '新增', 6801, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:add', '#', 103, 1, now(), 'button'),
  (8403, '编辑', 6801, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:edit', '#', 103, 1, now(), 'button'),
  (8404, '删除', 6801, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:remove', '#', 103, 1, now(), 'button'),
  (8405, '查询', 6802, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:query', '#', 103, 1, now(), 'button'),
  (8406, '新增', 6802, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:add', '#', 103, 1, now(), 'button'),
  (8407, '编辑', 6802, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:edit', '#', 103, 1, now(), 'button'),
  (8408, '删除', 6802, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:remove', '#', 103, 1, now(), 'button'),
  (8409, '查询', 6803, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:query', '#', 103, 1, now(), 'button'),
  (8410, '新增', 6803, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:add', '#', 103, 1, now(), 'button'),
  (8411, '编辑', 6803, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:edit', '#', 103, 1, now(), 'button'),
  (8412, '删除', 6803, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:remove', '#', 103, 1, now(), 'button'),
  (8413, '查询', 6804, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:query', '#', 103, 1, now(), 'button'),
  (8414, '新增', 6804, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:add', '#', 103, 1, now(), 'button'),
  (8415, '编辑', 6804, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:edit', '#', 103, 1, now(), 'button'),
  (8416, '删除', 6804, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pltextra:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6800), (1,6801), (1,6802), (1,6803), (1,6804), (1,8401), (1,8402), (1,8403), (1,8404), (1,8405), (1,8406), (1,8407), (1,8408), (1,8409), (1,8410), (1,8411), (1,8412), (1,8413), (1,8414), (1,8415), (1,8416), (6,6800), (6,6801), (6,6802), (6,6803), (6,6804), (6,8401), (6,8402), (6,8403), (6,8404), (6,8405), (6,8406), (6,8407), (6,8408), (6,8409), (6,8410), (6,8411), (6,8412), (6,8413), (6,8414), (6,8415), (6,8416)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6800','zh-CN','平台补充'),('menu','6800','en-US','Platform Extras'),('menu','6800','pt-BR','Platform Extras'),('menu','6800','fr-FR','Platform Extras'),('menu','6800','ur-PK','پلیٹ فارم اضافی'),('menu','6800','bn-BD','Platform Extras'),
  ('menu','6801','zh-CN','工作流部署表单'),('menu','6801','en-US','Workflow Deploy Forms'),('menu','6801','pt-BR','Workflow Deploy Forms'),('menu','6801','fr-FR','Workflow Deploy Forms'),('menu','6801','ur-PK','ورک فلو ڈیپلائے فارمز'),('menu','6801','bn-BD','Workflow Deploy Forms'),
  ('table','wf_deploy_form','zh-CN','工作流部署表单'),('table','wf_deploy_form','en-US','Workflow Deploy Forms'),('table','wf_deploy_form','pt-BR','Workflow Deploy Forms'),('table','wf_deploy_form','fr-FR','Workflow Deploy Forms'),('table','wf_deploy_form','ur-PK','ورک فلو ڈیپلائے فارمز'),('table','wf_deploy_form','bn-BD','Workflow Deploy Forms'),
  ('menu','6802','zh-CN','应用用户协议'),('menu','6802','en-US','APP User Agreement'),('menu','6802','pt-BR','APP User Agreement'),('menu','6802','fr-FR','APP User Agreement'),('menu','6802','ur-PK','APP User Agreement'),('menu','6802','bn-BD','APP User Agreement'),
  ('table','app_user_agreement','zh-CN','应用用户协议'),('table','app_user_agreement','en-US','APP User Agreement'),('table','app_user_agreement','pt-BR','APP User Agreement'),('table','app_user_agreement','fr-FR','APP User Agreement'),('table','app_user_agreement','ur-PK','APP User Agreement'),('table','app_user_agreement','bn-BD','APP User Agreement'),
  ('menu','6803','zh-CN','核心模块'),('menu','6803','en-US','CORE Module'),('menu','6803','pt-BR','CORE Module'),('menu','6803','fr-FR','CORE Module'),('menu','6803','ur-PK','CORE Module'),('menu','6803','bn-BD','CORE Module'),
  ('table','core_module','zh-CN','核心模块'),('table','core_module','en-US','CORE Module'),('table','core_module','pt-BR','CORE Module'),('table','core_module','fr-FR','CORE Module'),('table','core_module','ur-PK','CORE Module'),('table','core_module','bn-BD','CORE Module'),
  ('menu','6804','zh-CN','报表明细'),('menu','6804','en-US','REPORT Item'),('menu','6804','pt-BR','REPORT Item'),('menu','6804','fr-FR','REPORT Item'),('menu','6804','ur-PK','REPORT Item'),('menu','6804','bn-BD','REPORT Item'),
  ('table','report_item','zh-CN','报表明细'),('table','report_item','en-US','REPORT Item'),('table','report_item','pt-BR','REPORT Item'),('table','report_item','fr-FR','REPORT Item'),('table','report_item','ur-PK','REPORT Item'),('table','report_item','bn-BD','REPORT Item')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
