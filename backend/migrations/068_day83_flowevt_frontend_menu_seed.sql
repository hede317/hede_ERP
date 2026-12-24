-- 068: Day 83 / Batch FLW —— 事件流引擎目录（1 目录 + 8 个真实表页面 + 32 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6300, '事件流引擎', 0, 116, '/flow-event', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'flowevt'),
  (6301, '事件流通道定义', 6300, 1, '/flow-event/channel-definition', 'generic/flw_channel_definition', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6302, '事件流事件数据库变更日志', 6300, 2, '/flow-event/ev-databasechangelog', 'generic/flw_ev_databasechangelog', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6303, '事件流事件数据库变更日志锁', 6300, 3, '/flow-event/ev-databasechangeloglock', 'generic/flw_ev_databasechangeloglock', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6304, '事件流事件定义', 6300, 4, '/flow-event/event-definition', 'generic/flw_event_definition', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6305, '事件流事件部署', 6300, 5, '/flow-event/event-deployment', 'generic/flw_event_deployment', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6306, '事件流事件资源', 6300, 6, '/flow-event/event-resource', 'generic/flw_event_resource', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6307, '事件流运行时批次', 6300, 7, '/flow-event/ru-batch', 'generic/flw_ru_batch', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt'),
  (6308, '事件流运行时批次分片', 6300, 8, '/flow-event/ru-batch-part', 'generic/flw_ru_batch_part', NULL, 1, 0, 'C', '0', '0', 'flowevt:table:list', 'system', 103, 1, now(), 'flowevt')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7901, '查询', 6301, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7902, '新增', 6301, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7903, '编辑', 6301, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7904, '删除', 6301, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7905, '查询', 6302, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7906, '新增', 6302, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7907, '编辑', 6302, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7908, '删除', 6302, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7909, '查询', 6303, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7910, '新增', 6303, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7911, '编辑', 6303, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7912, '删除', 6303, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7913, '查询', 6304, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7914, '新增', 6304, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7915, '编辑', 6304, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7916, '删除', 6304, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7917, '查询', 6305, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7918, '新增', 6305, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7919, '编辑', 6305, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7920, '删除', 6305, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7921, '查询', 6306, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7922, '新增', 6306, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7923, '编辑', 6306, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7924, '删除', 6306, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7925, '查询', 6307, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7926, '新增', 6307, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7927, '编辑', 6307, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7928, '删除', 6307, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button'),
  (7929, '查询', 6308, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:query', '#', 103, 1, now(), 'button'),
  (7930, '新增', 6308, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:add', '#', 103, 1, now(), 'button'),
  (7931, '编辑', 6308, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:edit', '#', 103, 1, now(), 'button'),
  (7932, '删除', 6308, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'flowevt:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6300), (1,6301), (1,6302), (1,6303), (1,6304), (1,6305), (1,6306), (1,6307), (1,6308), (1,7901), (1,7902), (1,7903), (1,7904), (1,7905), (1,7906), (1,7907), (1,7908), (1,7909), (1,7910), (1,7911), (1,7912), (1,7913), (1,7914), (1,7915), (1,7916), (1,7917), (1,7918), (1,7919), (1,7920), (1,7921), (1,7922), (1,7923), (1,7924), (1,7925), (1,7926), (1,7927), (1,7928), (1,7929), (1,7930), (1,7931), (1,7932), (6,6300), (6,6301), (6,6302), (6,6303), (6,6304), (6,6305), (6,6306), (6,6307), (6,6308), (6,7901), (6,7902), (6,7903), (6,7904), (6,7905), (6,7906), (6,7907), (6,7908), (6,7909), (6,7910), (6,7911), (6,7912), (6,7913), (6,7914), (6,7915), (6,7916), (6,7917), (6,7918), (6,7919), (6,7920), (6,7921), (6,7922), (6,7923), (6,7924), (6,7925), (6,7926), (6,7927), (6,7928), (6,7929), (6,7930), (6,7931), (6,7932)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6300','zh-CN','事件流引擎'),('menu','6300','en-US','Flow Event Engine'),('menu','6300','pt-BR','Flow Event Engine'),('menu','6300','fr-FR','Flow Event Engine'),('menu','6300','ur-PK','فلو ایونٹ انجن'),('menu','6300','bn-BD','Flow Event Engine'),
  ('menu','6301','zh-CN','事件流通道定义'),('menu','6301','en-US','Event Channel Definitions'),('menu','6301','pt-BR','Event Channel Definitions'),('menu','6301','fr-FR','Event Channel Definitions'),('menu','6301','ur-PK','ایونٹ چینل تعریفات'),('menu','6301','bn-BD','Event Channel Definitions'),
  ('table','flw_channel_definition','zh-CN','事件流通道定义'),('table','flw_channel_definition','en-US','Event Channel Definitions'),('table','flw_channel_definition','pt-BR','Event Channel Definitions'),('table','flw_channel_definition','fr-FR','Event Channel Definitions'),('table','flw_channel_definition','ur-PK','ایونٹ چینل تعریفات'),('table','flw_channel_definition','bn-BD','Event Channel Definitions'),
  ('menu','6302','zh-CN','事件流事件数据库变更日志'),('menu','6302','en-US','FLW Ev Databasechangelog'),('menu','6302','pt-BR','FLW Ev Databasechangelog'),('menu','6302','fr-FR','FLW Ev Databasechangelog'),('menu','6302','ur-PK','FLW Ev Databasechangelog'),('menu','6302','bn-BD','FLW Ev Databasechangelog'),
  ('table','flw_ev_databasechangelog','zh-CN','事件流事件数据库变更日志'),('table','flw_ev_databasechangelog','en-US','FLW Ev Databasechangelog'),('table','flw_ev_databasechangelog','pt-BR','FLW Ev Databasechangelog'),('table','flw_ev_databasechangelog','fr-FR','FLW Ev Databasechangelog'),('table','flw_ev_databasechangelog','ur-PK','FLW Ev Databasechangelog'),('table','flw_ev_databasechangelog','bn-BD','FLW Ev Databasechangelog'),
  ('menu','6303','zh-CN','事件流事件数据库变更日志锁'),('menu','6303','en-US','FLW Ev Databasechangeloglock'),('menu','6303','pt-BR','FLW Ev Databasechangeloglock'),('menu','6303','fr-FR','FLW Ev Databasechangeloglock'),('menu','6303','ur-PK','FLW Ev Databasechangeloglock'),('menu','6303','bn-BD','FLW Ev Databasechangeloglock'),
  ('table','flw_ev_databasechangeloglock','zh-CN','事件流事件数据库变更日志锁'),('table','flw_ev_databasechangeloglock','en-US','FLW Ev Databasechangeloglock'),('table','flw_ev_databasechangeloglock','pt-BR','FLW Ev Databasechangeloglock'),('table','flw_ev_databasechangeloglock','fr-FR','FLW Ev Databasechangeloglock'),('table','flw_ev_databasechangeloglock','ur-PK','FLW Ev Databasechangeloglock'),('table','flw_ev_databasechangeloglock','bn-BD','FLW Ev Databasechangeloglock'),
  ('menu','6304','zh-CN','事件流事件定义'),('menu','6304','en-US','FLW Event Definition'),('menu','6304','pt-BR','FLW Event Definition'),('menu','6304','fr-FR','FLW Event Definition'),('menu','6304','ur-PK','FLW Event Definition'),('menu','6304','bn-BD','FLW Event Definition'),
  ('table','flw_event_definition','zh-CN','事件流事件定义'),('table','flw_event_definition','en-US','FLW Event Definition'),('table','flw_event_definition','pt-BR','FLW Event Definition'),('table','flw_event_definition','fr-FR','FLW Event Definition'),('table','flw_event_definition','ur-PK','FLW Event Definition'),('table','flw_event_definition','bn-BD','FLW Event Definition'),
  ('menu','6305','zh-CN','事件流事件部署'),('menu','6305','en-US','FLW Event Deployment'),('menu','6305','pt-BR','FLW Event Deployment'),('menu','6305','fr-FR','FLW Event Deployment'),('menu','6305','ur-PK','FLW Event Deployment'),('menu','6305','bn-BD','FLW Event Deployment'),
  ('table','flw_event_deployment','zh-CN','事件流事件部署'),('table','flw_event_deployment','en-US','FLW Event Deployment'),('table','flw_event_deployment','pt-BR','FLW Event Deployment'),('table','flw_event_deployment','fr-FR','FLW Event Deployment'),('table','flw_event_deployment','ur-PK','FLW Event Deployment'),('table','flw_event_deployment','bn-BD','FLW Event Deployment'),
  ('menu','6306','zh-CN','事件流事件资源'),('menu','6306','en-US','FLW Event Resource'),('menu','6306','pt-BR','FLW Event Resource'),('menu','6306','fr-FR','FLW Event Resource'),('menu','6306','ur-PK','FLW Event Resource'),('menu','6306','bn-BD','FLW Event Resource'),
  ('table','flw_event_resource','zh-CN','事件流事件资源'),('table','flw_event_resource','en-US','FLW Event Resource'),('table','flw_event_resource','pt-BR','FLW Event Resource'),('table','flw_event_resource','fr-FR','FLW Event Resource'),('table','flw_event_resource','ur-PK','FLW Event Resource'),('table','flw_event_resource','bn-BD','FLW Event Resource'),
  ('menu','6307','zh-CN','事件流运行时批次'),('menu','6307','en-US','FLW Ru Batch'),('menu','6307','pt-BR','FLW Ru Batch'),('menu','6307','fr-FR','FLW Ru Batch'),('menu','6307','ur-PK','FLW Ru Batch'),('menu','6307','bn-BD','FLW Ru Batch'),
  ('table','flw_ru_batch','zh-CN','事件流运行时批次'),('table','flw_ru_batch','en-US','FLW Ru Batch'),('table','flw_ru_batch','pt-BR','FLW Ru Batch'),('table','flw_ru_batch','fr-FR','FLW Ru Batch'),('table','flw_ru_batch','ur-PK','FLW Ru Batch'),('table','flw_ru_batch','bn-BD','FLW Ru Batch'),
  ('menu','6308','zh-CN','事件流运行时批次分片'),('menu','6308','en-US','FLW Ru Batch Part'),('menu','6308','pt-BR','FLW Ru Batch Part'),('menu','6308','fr-FR','FLW Ru Batch Part'),('menu','6308','ur-PK','FLW Ru Batch Part'),('menu','6308','bn-BD','FLW Ru Batch Part'),
  ('table','flw_ru_batch_part','zh-CN','事件流运行时批次分片'),('table','flw_ru_batch_part','en-US','FLW Ru Batch Part'),('table','flw_ru_batch_part','pt-BR','FLW Ru Batch Part'),('table','flw_ru_batch_part','fr-FR','FLW Ru Batch Part'),('table','flw_ru_batch_part','ur-PK','FLW Ru Batch Part'),('table','flw_ru_batch_part','bn-BD','FLW Ru Batch Part')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
