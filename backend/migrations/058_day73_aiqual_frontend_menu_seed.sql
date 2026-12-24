-- 058: Day 73 / Batch AI-QUAL —— AI 质量评测目录（1 目录 + 5 个真实表页面 + 20 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5300, 'AI 质量评测', 0, 106, '/ai-quality', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'aiqual'),
  (5301, 'AI质量数据集文档', 5300, 1, '/ai-quality/quality-dataset-document', 'generic/ai_quality_dataset_document', NULL, 1, 0, 'C', '0', '0', 'aiqual:table:list', 'system', 103, 1, now(), 'aiqual'),
  (5302, 'AI质量数据集导入', 5300, 2, '/ai-quality/quality-dataset-import', 'generic/ai_quality_dataset_import', NULL, 1, 0, 'C', '0', '0', 'aiqual:table:list', 'system', 103, 1, now(), 'aiqual'),
  (5303, 'AI质量试用', 5300, 3, '/ai-quality/quality-trial', 'generic/ai_quality_trial', NULL, 1, 0, 'C', '0', '0', 'aiqual:table:list', 'system', 103, 1, now(), 'aiqual'),
  (5304, 'AI质量试用调用', 5300, 4, '/ai-quality/quality-trial-call', 'generic/ai_quality_trial_call', NULL, 1, 0, 'C', '0', '0', 'aiqual:table:list', 'system', 103, 1, now(), 'aiqual'),
  (5305, 'AI质量试用明细', 5300, 5, '/ai-quality/quality-trial-item', 'generic/ai_quality_trial_item', NULL, 1, 0, 'C', '0', '0', 'aiqual:table:list', 'system', 103, 1, now(), 'aiqual')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6901, '查询', 5301, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:query', '#', 103, 1, now(), 'button'),
  (6902, '新增', 5301, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:add', '#', 103, 1, now(), 'button'),
  (6903, '编辑', 5301, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:edit', '#', 103, 1, now(), 'button'),
  (6904, '删除', 5301, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:remove', '#', 103, 1, now(), 'button'),
  (6905, '查询', 5302, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:query', '#', 103, 1, now(), 'button'),
  (6906, '新增', 5302, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:add', '#', 103, 1, now(), 'button'),
  (6907, '编辑', 5302, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:edit', '#', 103, 1, now(), 'button'),
  (6908, '删除', 5302, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:remove', '#', 103, 1, now(), 'button'),
  (6909, '查询', 5303, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:query', '#', 103, 1, now(), 'button'),
  (6910, '新增', 5303, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:add', '#', 103, 1, now(), 'button'),
  (6911, '编辑', 5303, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:edit', '#', 103, 1, now(), 'button'),
  (6912, '删除', 5303, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:remove', '#', 103, 1, now(), 'button'),
  (6913, '查询', 5304, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:query', '#', 103, 1, now(), 'button'),
  (6914, '新增', 5304, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:add', '#', 103, 1, now(), 'button'),
  (6915, '编辑', 5304, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:edit', '#', 103, 1, now(), 'button'),
  (6916, '删除', 5304, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:remove', '#', 103, 1, now(), 'button'),
  (6917, '查询', 5305, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:query', '#', 103, 1, now(), 'button'),
  (6918, '新增', 5305, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:add', '#', 103, 1, now(), 'button'),
  (6919, '编辑', 5305, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:edit', '#', 103, 1, now(), 'button'),
  (6920, '删除', 5305, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiqual:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5300), (1,5301), (1,5302), (1,5303), (1,5304), (1,5305), (1,6901), (1,6902), (1,6903), (1,6904), (1,6905), (1,6906), (1,6907), (1,6908), (1,6909), (1,6910), (1,6911), (1,6912), (1,6913), (1,6914), (1,6915), (1,6916), (1,6917), (1,6918), (1,6919), (1,6920), (6,5300), (6,5301), (6,5302), (6,5303), (6,5304), (6,5305), (6,6901), (6,6902), (6,6903), (6,6904), (6,6905), (6,6906), (6,6907), (6,6908), (6,6909), (6,6910), (6,6911), (6,6912), (6,6913), (6,6914), (6,6915), (6,6916), (6,6917), (6,6918), (6,6919), (6,6920)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5300','zh-CN','AI 质量评测'),('menu','5300','en-US','AI Quality & Trials'),('menu','5300','pt-BR','AI Quality & Trials'),('menu','5300','fr-FR','AI Quality & Trials'),('menu','5300','ur-PK','AI کوالٹی اور ٹرائلز'),('menu','5300','bn-BD','AI Quality & Trials'),
  ('menu','5301','zh-CN','AI质量数据集文档'),('menu','5301','en-US','AI Quality Dataset Documents'),('menu','5301','pt-BR','AI Quality Dataset Documents'),('menu','5301','fr-FR','AI Quality Dataset Documents'),('menu','5301','ur-PK','AI کوالٹی ڈیٹاسیٹ دستاویزات'),('menu','5301','bn-BD','AI Quality Dataset Documents'),
  ('table','ai_quality_dataset_document','zh-CN','AI质量数据集文档'),('table','ai_quality_dataset_document','en-US','AI Quality Dataset Documents'),('table','ai_quality_dataset_document','pt-BR','AI Quality Dataset Documents'),('table','ai_quality_dataset_document','fr-FR','AI Quality Dataset Documents'),('table','ai_quality_dataset_document','ur-PK','AI کوالٹی ڈیٹاسیٹ دستاویزات'),('table','ai_quality_dataset_document','bn-BD','AI Quality Dataset Documents'),
  ('menu','5302','zh-CN','AI质量数据集导入'),('menu','5302','en-US','AI Quality Dataset Import'),('menu','5302','pt-BR','AI Quality Dataset Import'),('menu','5302','fr-FR','AI Quality Dataset Import'),('menu','5302','ur-PK','AI Quality Dataset Import'),('menu','5302','bn-BD','AI Quality Dataset Import'),
  ('table','ai_quality_dataset_import','zh-CN','AI质量数据集导入'),('table','ai_quality_dataset_import','en-US','AI Quality Dataset Import'),('table','ai_quality_dataset_import','pt-BR','AI Quality Dataset Import'),('table','ai_quality_dataset_import','fr-FR','AI Quality Dataset Import'),('table','ai_quality_dataset_import','ur-PK','AI Quality Dataset Import'),('table','ai_quality_dataset_import','bn-BD','AI Quality Dataset Import'),
  ('menu','5303','zh-CN','AI质量试用'),('menu','5303','en-US','AI Quality Trial'),('menu','5303','pt-BR','AI Quality Trial'),('menu','5303','fr-FR','AI Quality Trial'),('menu','5303','ur-PK','AI Quality Trial'),('menu','5303','bn-BD','AI Quality Trial'),
  ('table','ai_quality_trial','zh-CN','AI质量试用'),('table','ai_quality_trial','en-US','AI Quality Trial'),('table','ai_quality_trial','pt-BR','AI Quality Trial'),('table','ai_quality_trial','fr-FR','AI Quality Trial'),('table','ai_quality_trial','ur-PK','AI Quality Trial'),('table','ai_quality_trial','bn-BD','AI Quality Trial'),
  ('menu','5304','zh-CN','AI质量试用调用'),('menu','5304','en-US','AI Quality Trial Call'),('menu','5304','pt-BR','AI Quality Trial Call'),('menu','5304','fr-FR','AI Quality Trial Call'),('menu','5304','ur-PK','AI Quality Trial Call'),('menu','5304','bn-BD','AI Quality Trial Call'),
  ('table','ai_quality_trial_call','zh-CN','AI质量试用调用'),('table','ai_quality_trial_call','en-US','AI Quality Trial Call'),('table','ai_quality_trial_call','pt-BR','AI Quality Trial Call'),('table','ai_quality_trial_call','fr-FR','AI Quality Trial Call'),('table','ai_quality_trial_call','ur-PK','AI Quality Trial Call'),('table','ai_quality_trial_call','bn-BD','AI Quality Trial Call'),
  ('menu','5305','zh-CN','AI质量试用明细'),('menu','5305','en-US','AI Quality Trial Item'),('menu','5305','pt-BR','AI Quality Trial Item'),('menu','5305','fr-FR','AI Quality Trial Item'),('menu','5305','ur-PK','AI Quality Trial Item'),('menu','5305','bn-BD','AI Quality Trial Item'),
  ('table','ai_quality_trial_item','zh-CN','AI质量试用明细'),('table','ai_quality_trial_item','en-US','AI Quality Trial Item'),('table','ai_quality_trial_item','pt-BR','AI Quality Trial Item'),('table','ai_quality_trial_item','fr-FR','AI Quality Trial Item'),('table','ai_quality_trial_item','ur-PK','AI Quality Trial Item'),('table','ai_quality_trial_item','bn-BD','AI Quality Trial Item')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
