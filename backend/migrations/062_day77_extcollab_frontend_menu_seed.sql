-- 062: Day 77 / Batch EXT-A —— 扩展协作档案目录（1 目录 + 9 个真实表页面 + 36 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5700, '扩展协作档案', 0, 110, '/ext-collab', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'extcollab'),
  (5701, 'AI Agent', 5700, 1, '/ext-collab/ai-agent', 'generic/ext_ai_agent', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5702, 'AI 文档分段', 5700, 2, '/ext-collab/ai-chunk', 'generic/ext_ai_chunk', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5703, '聊天群组', 5700, 3, '/ext-collab/chat-group', 'generic/ext_chat_group', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5704, '扩展会话成员', 5700, 4, '/ext-collab/chat-member', 'generic/ext_chat_member', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5705, '聊天消息', 5700, 5, '/ext-collab/chat-message', 'generic/ext_chat_message', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5706, '事件消息', 5700, 6, '/ext-collab/event-message', 'generic/ext_event_message', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5707, '站点', 5700, 7, '/ext-collab/station', 'generic/ext_station', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5708, '园区', 5700, 8, '/ext-collab/campus', 'generic/ext_campus', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab'),
  (5709, '安灯事件', 5700, 9, '/ext-collab/mes-andon', 'generic/ext_mes_andon', NULL, 1, 0, 'C', '0', '0', 'extcollab:table:list', 'system', 103, 1, now(), 'extcollab')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7301, '查询', 5701, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7302, '新增', 5701, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7303, '编辑', 5701, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7304, '删除', 5701, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7305, '查询', 5702, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7306, '新增', 5702, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7307, '编辑', 5702, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7308, '删除', 5702, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7309, '查询', 5703, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7310, '新增', 5703, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7311, '编辑', 5703, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7312, '删除', 5703, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7313, '查询', 5704, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7314, '新增', 5704, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7315, '编辑', 5704, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7316, '删除', 5704, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7317, '查询', 5705, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7318, '新增', 5705, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7319, '编辑', 5705, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7320, '删除', 5705, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7321, '查询', 5706, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7322, '新增', 5706, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7323, '编辑', 5706, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7324, '删除', 5706, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7325, '查询', 5707, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7326, '新增', 5707, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7327, '编辑', 5707, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7328, '删除', 5707, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7329, '查询', 5708, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7330, '新增', 5708, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7331, '编辑', 5708, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7332, '删除', 5708, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button'),
  (7333, '查询', 5709, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:query', '#', 103, 1, now(), 'button'),
  (7334, '新增', 5709, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:add', '#', 103, 1, now(), 'button'),
  (7335, '编辑', 5709, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:edit', '#', 103, 1, now(), 'button'),
  (7336, '删除', 5709, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extcollab:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5700), (1,5701), (1,5702), (1,5703), (1,5704), (1,5705), (1,5706), (1,5707), (1,5708), (1,5709), (1,7301), (1,7302), (1,7303), (1,7304), (1,7305), (1,7306), (1,7307), (1,7308), (1,7309), (1,7310), (1,7311), (1,7312), (1,7313), (1,7314), (1,7315), (1,7316), (1,7317), (1,7318), (1,7319), (1,7320), (1,7321), (1,7322), (1,7323), (1,7324), (1,7325), (1,7326), (1,7327), (1,7328), (1,7329), (1,7330), (1,7331), (1,7332), (1,7333), (1,7334), (1,7335), (1,7336), (6,5700), (6,5701), (6,5702), (6,5703), (6,5704), (6,5705), (6,5706), (6,5707), (6,5708), (6,5709), (6,7301), (6,7302), (6,7303), (6,7304), (6,7305), (6,7306), (6,7307), (6,7308), (6,7309), (6,7310), (6,7311), (6,7312), (6,7313), (6,7314), (6,7315), (6,7316), (6,7317), (6,7318), (6,7319), (6,7320), (6,7321), (6,7322), (6,7323), (6,7324), (6,7325), (6,7326), (6,7327), (6,7328), (6,7329), (6,7330), (6,7331), (6,7332), (6,7333), (6,7334), (6,7335), (6,7336)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5700','zh-CN','扩展协作档案'),('menu','5700','en-US','Extension Collaboration'),('menu','5700','pt-BR','Extension Collaboration'),('menu','5700','fr-FR','Extension Collaboration'),('menu','5700','ur-PK','ایکسٹینشن تعاون'),('menu','5700','bn-BD','Extension Collaboration'),
  ('menu','5701','zh-CN','AI Agent'),('menu','5701','en-US','AI Agents'),('menu','5701','pt-BR','AI Agents'),('menu','5701','fr-FR','AI Agents'),('menu','5701','ur-PK','AI ایجنٹس'),('menu','5701','bn-BD','AI Agents'),
  ('table','ext_ai_agent','zh-CN','AI Agent'),('table','ext_ai_agent','en-US','AI Agents'),('table','ext_ai_agent','pt-BR','AI Agents'),('table','ext_ai_agent','fr-FR','AI Agents'),('table','ext_ai_agent','ur-PK','AI ایجنٹس'),('table','ext_ai_agent','bn-BD','AI Agents'),
  ('menu','5702','zh-CN','AI 文档分段'),('menu','5702','en-US','AI Document Chunks'),('menu','5702','pt-BR','AI Document Chunks'),('menu','5702','fr-FR','AI Document Chunks'),('menu','5702','ur-PK','AI Document Chunks'),('menu','5702','bn-BD','AI Document Chunks'),
  ('table','ext_ai_chunk','zh-CN','AI 文档分段'),('table','ext_ai_chunk','en-US','AI Document Chunks'),('table','ext_ai_chunk','pt-BR','AI Document Chunks'),('table','ext_ai_chunk','fr-FR','AI Document Chunks'),('table','ext_ai_chunk','ur-PK','AI Document Chunks'),('table','ext_ai_chunk','bn-BD','AI Document Chunks'),
  ('menu','5703','zh-CN','聊天群组'),('menu','5703','en-US','Chat Groups'),('menu','5703','pt-BR','Chat Groups'),('menu','5703','fr-FR','Chat Groups'),('menu','5703','ur-PK','Chat Groups'),('menu','5703','bn-BD','Chat Groups'),
  ('table','ext_chat_group','zh-CN','聊天群组'),('table','ext_chat_group','en-US','Chat Groups'),('table','ext_chat_group','pt-BR','Chat Groups'),('table','ext_chat_group','fr-FR','Chat Groups'),('table','ext_chat_group','ur-PK','Chat Groups'),('table','ext_chat_group','bn-BD','Chat Groups'),
  ('menu','5704','zh-CN','扩展会话成员'),('menu','5704','en-US','EXT Chat Member'),('menu','5704','pt-BR','EXT Chat Member'),('menu','5704','fr-FR','EXT Chat Member'),('menu','5704','ur-PK','EXT Chat Member'),('menu','5704','bn-BD','EXT Chat Member'),
  ('table','ext_chat_member','zh-CN','扩展会话成员'),('table','ext_chat_member','en-US','EXT Chat Member'),('table','ext_chat_member','pt-BR','EXT Chat Member'),('table','ext_chat_member','fr-FR','EXT Chat Member'),('table','ext_chat_member','ur-PK','EXT Chat Member'),('table','ext_chat_member','bn-BD','EXT Chat Member'),
  ('menu','5705','zh-CN','聊天消息'),('menu','5705','en-US','Chat Messages'),('menu','5705','pt-BR','Chat Messages'),('menu','5705','fr-FR','Chat Messages'),('menu','5705','ur-PK','Chat Messages'),('menu','5705','bn-BD','Chat Messages'),
  ('table','ext_chat_message','zh-CN','聊天消息'),('table','ext_chat_message','en-US','Chat Messages'),('table','ext_chat_message','pt-BR','Chat Messages'),('table','ext_chat_message','fr-FR','Chat Messages'),('table','ext_chat_message','ur-PK','Chat Messages'),('table','ext_chat_message','bn-BD','Chat Messages'),
  ('menu','5706','zh-CN','事件消息'),('menu','5706','en-US','Event Messages'),('menu','5706','pt-BR','Event Messages'),('menu','5706','fr-FR','Event Messages'),('menu','5706','ur-PK','Event Messages'),('menu','5706','bn-BD','Event Messages'),
  ('table','ext_event_message','zh-CN','事件消息'),('table','ext_event_message','en-US','Event Messages'),('table','ext_event_message','pt-BR','Event Messages'),('table','ext_event_message','fr-FR','Event Messages'),('table','ext_event_message','ur-PK','Event Messages'),('table','ext_event_message','bn-BD','Event Messages'),
  ('menu','5707','zh-CN','站点'),('menu','5707','en-US','Stations'),('menu','5707','pt-BR','Stations'),('menu','5707','fr-FR','Stations'),('menu','5707','ur-PK','Stations'),('menu','5707','bn-BD','Stations'),
  ('table','ext_station','zh-CN','站点'),('table','ext_station','en-US','Stations'),('table','ext_station','pt-BR','Stations'),('table','ext_station','fr-FR','Stations'),('table','ext_station','ur-PK','Stations'),('table','ext_station','bn-BD','Stations'),
  ('menu','5708','zh-CN','园区'),('menu','5708','en-US','Campuses'),('menu','5708','pt-BR','Campuses'),('menu','5708','fr-FR','Campuses'),('menu','5708','ur-PK','Campuses'),('menu','5708','bn-BD','Campuses'),
  ('table','ext_campus','zh-CN','园区'),('table','ext_campus','en-US','Campuses'),('table','ext_campus','pt-BR','Campuses'),('table','ext_campus','fr-FR','Campuses'),('table','ext_campus','ur-PK','Campuses'),('table','ext_campus','bn-BD','Campuses'),
  ('menu','5709','zh-CN','安灯事件'),('menu','5709','en-US','Andon Events'),('menu','5709','pt-BR','Andon Events'),('menu','5709','fr-FR','Andon Events'),('menu','5709','ur-PK','Andon Events'),('menu','5709','bn-BD','Andon Events'),
  ('table','ext_mes_andon','zh-CN','安灯事件'),('table','ext_mes_andon','en-US','Andon Events'),('table','ext_mes_andon','pt-BR','Andon Events'),('table','ext_mes_andon','fr-FR','Andon Events'),('table','ext_mes_andon','ur-PK','Andon Events'),('table','ext_mes_andon','bn-BD','Andon Events')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
