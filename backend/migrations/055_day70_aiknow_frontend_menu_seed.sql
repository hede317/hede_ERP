-- 055: Day 70 / Batch AI-KNOW —— AI 知识库目录（1 目录 + 9 个真实表页面 + 36 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5000, 'AI 知识库', 0, 103, '/ai-knowledge', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'aiknow'),
  (5001, 'AI知识内容审计', 5000, 1, '/ai-knowledge/knowledge-content-audit', 'generic/ai_knowledge_content_audit', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5002, 'AI知识内容文档', 5000, 2, '/ai-knowledge/knowledge-content-document', 'generic/ai_knowledge_content_document', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5003, 'AI知识内容头', 5000, 3, '/ai-knowledge/knowledge-content-head', 'generic/ai_knowledge_content_head', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5004, 'AI知识内容库', 5000, 4, '/ai-knowledge/knowledge-content-library', 'generic/ai_knowledge_content_library', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5005, 'AI知识内容放行', 5000, 5, '/ai-knowledge/knowledge-content-release', 'generic/ai_knowledge_content_release', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5006, 'AI 知识文档', 5000, 6, '/ai-knowledge/knowledge-document', 'generic/ai_knowledge_document', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5007, 'AI知识文档任务', 5000, 7, '/ai-knowledge/knowledge-document-job', 'generic/ai_knowledge_document_job', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5008, 'AI知识文档页面', 5000, 8, '/ai-knowledge/knowledge-document-page', 'generic/ai_knowledge_document_page', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow'),
  (5009, 'AIMCP市场工具', 5000, 9, '/ai-knowledge/mcp-market-tool', 'generic/ai_mcp_market_tool', NULL, 1, 0, 'C', '0', '0', 'aiknow:table:list', 'system', 103, 1, now(), 'aiknow')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6601, '查询', 5001, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6602, '新增', 5001, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6603, '编辑', 5001, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6604, '删除', 5001, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6605, '查询', 5002, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6606, '新增', 5002, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6607, '编辑', 5002, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6608, '删除', 5002, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6609, '查询', 5003, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6610, '新增', 5003, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6611, '编辑', 5003, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6612, '删除', 5003, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6613, '查询', 5004, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6614, '新增', 5004, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6615, '编辑', 5004, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6616, '删除', 5004, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6617, '查询', 5005, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6618, '新增', 5005, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6619, '编辑', 5005, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6620, '删除', 5005, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6621, '查询', 5006, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6622, '新增', 5006, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6623, '编辑', 5006, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6624, '删除', 5006, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6625, '查询', 5007, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6626, '新增', 5007, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6627, '编辑', 5007, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6628, '删除', 5007, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6629, '查询', 5008, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6630, '新增', 5008, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6631, '编辑', 5008, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6632, '删除', 5008, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button'),
  (6633, '查询', 5009, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:query', '#', 103, 1, now(), 'button'),
  (6634, '新增', 5009, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:add', '#', 103, 1, now(), 'button'),
  (6635, '编辑', 5009, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:edit', '#', 103, 1, now(), 'button'),
  (6636, '删除', 5009, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'aiknow:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5000), (1,5001), (1,5002), (1,5003), (1,5004), (1,5005), (1,5006), (1,5007), (1,5008), (1,5009), (1,6601), (1,6602), (1,6603), (1,6604), (1,6605), (1,6606), (1,6607), (1,6608), (1,6609), (1,6610), (1,6611), (1,6612), (1,6613), (1,6614), (1,6615), (1,6616), (1,6617), (1,6618), (1,6619), (1,6620), (1,6621), (1,6622), (1,6623), (1,6624), (1,6625), (1,6626), (1,6627), (1,6628), (1,6629), (1,6630), (1,6631), (1,6632), (1,6633), (1,6634), (1,6635), (1,6636), (6,5000), (6,5001), (6,5002), (6,5003), (6,5004), (6,5005), (6,5006), (6,5007), (6,5008), (6,5009), (6,6601), (6,6602), (6,6603), (6,6604), (6,6605), (6,6606), (6,6607), (6,6608), (6,6609), (6,6610), (6,6611), (6,6612), (6,6613), (6,6614), (6,6615), (6,6616), (6,6617), (6,6618), (6,6619), (6,6620), (6,6621), (6,6622), (6,6623), (6,6624), (6,6625), (6,6626), (6,6627), (6,6628), (6,6629), (6,6630), (6,6631), (6,6632), (6,6633), (6,6634), (6,6635), (6,6636)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5000','zh-CN','AI 知识库'),('menu','5000','en-US','AI Knowledge Base'),('menu','5000','pt-BR','AI Knowledge Base'),('menu','5000','fr-FR','AI Knowledge Base'),('menu','5000','ur-PK','AI علمی ذخیرہ'),('menu','5000','bn-BD','AI Knowledge Base'),
  ('menu','5001','zh-CN','AI知识内容审计'),('menu','5001','en-US','AI Knowledge Content Audits'),('menu','5001','pt-BR','AI Knowledge Content Audits'),('menu','5001','fr-FR','AI Knowledge Content Audits'),('menu','5001','ur-PK','AI علمی مواد آڈٹ'),('menu','5001','bn-BD','AI Knowledge Content Audits'),
  ('table','ai_knowledge_content_audit','zh-CN','AI知识内容审计'),('table','ai_knowledge_content_audit','en-US','AI Knowledge Content Audits'),('table','ai_knowledge_content_audit','pt-BR','AI Knowledge Content Audits'),('table','ai_knowledge_content_audit','fr-FR','AI Knowledge Content Audits'),('table','ai_knowledge_content_audit','ur-PK','AI علمی مواد آڈٹ'),('table','ai_knowledge_content_audit','bn-BD','AI Knowledge Content Audits'),
  ('menu','5002','zh-CN','AI知识内容文档'),('menu','5002','en-US','AI Knowledge Content Document'),('menu','5002','pt-BR','AI Knowledge Content Document'),('menu','5002','fr-FR','AI Knowledge Content Document'),('menu','5002','ur-PK','AI Knowledge Content Document'),('menu','5002','bn-BD','AI Knowledge Content Document'),
  ('table','ai_knowledge_content_document','zh-CN','AI知识内容文档'),('table','ai_knowledge_content_document','en-US','AI Knowledge Content Document'),('table','ai_knowledge_content_document','pt-BR','AI Knowledge Content Document'),('table','ai_knowledge_content_document','fr-FR','AI Knowledge Content Document'),('table','ai_knowledge_content_document','ur-PK','AI Knowledge Content Document'),('table','ai_knowledge_content_document','bn-BD','AI Knowledge Content Document'),
  ('menu','5003','zh-CN','AI知识内容头'),('menu','5003','en-US','AI Knowledge Content Head'),('menu','5003','pt-BR','AI Knowledge Content Head'),('menu','5003','fr-FR','AI Knowledge Content Head'),('menu','5003','ur-PK','AI Knowledge Content Head'),('menu','5003','bn-BD','AI Knowledge Content Head'),
  ('table','ai_knowledge_content_head','zh-CN','AI知识内容头'),('table','ai_knowledge_content_head','en-US','AI Knowledge Content Head'),('table','ai_knowledge_content_head','pt-BR','AI Knowledge Content Head'),('table','ai_knowledge_content_head','fr-FR','AI Knowledge Content Head'),('table','ai_knowledge_content_head','ur-PK','AI Knowledge Content Head'),('table','ai_knowledge_content_head','bn-BD','AI Knowledge Content Head'),
  ('menu','5004','zh-CN','AI知识内容库'),('menu','5004','en-US','AI Knowledge Content Library'),('menu','5004','pt-BR','AI Knowledge Content Library'),('menu','5004','fr-FR','AI Knowledge Content Library'),('menu','5004','ur-PK','AI Knowledge Content Library'),('menu','5004','bn-BD','AI Knowledge Content Library'),
  ('table','ai_knowledge_content_library','zh-CN','AI知识内容库'),('table','ai_knowledge_content_library','en-US','AI Knowledge Content Library'),('table','ai_knowledge_content_library','pt-BR','AI Knowledge Content Library'),('table','ai_knowledge_content_library','fr-FR','AI Knowledge Content Library'),('table','ai_knowledge_content_library','ur-PK','AI Knowledge Content Library'),('table','ai_knowledge_content_library','bn-BD','AI Knowledge Content Library'),
  ('menu','5005','zh-CN','AI知识内容放行'),('menu','5005','en-US','AI Knowledge Content Release'),('menu','5005','pt-BR','AI Knowledge Content Release'),('menu','5005','fr-FR','AI Knowledge Content Release'),('menu','5005','ur-PK','AI Knowledge Content Release'),('menu','5005','bn-BD','AI Knowledge Content Release'),
  ('table','ai_knowledge_content_release','zh-CN','AI知识内容放行'),('table','ai_knowledge_content_release','en-US','AI Knowledge Content Release'),('table','ai_knowledge_content_release','pt-BR','AI Knowledge Content Release'),('table','ai_knowledge_content_release','fr-FR','AI Knowledge Content Release'),('table','ai_knowledge_content_release','ur-PK','AI Knowledge Content Release'),('table','ai_knowledge_content_release','bn-BD','AI Knowledge Content Release'),
  ('menu','5006','zh-CN','AI 知识文档'),('menu','5006','en-US','AI Knowledge Documents'),('menu','5006','pt-BR','AI Knowledge Documents'),('menu','5006','fr-FR','AI Knowledge Documents'),('menu','5006','ur-PK','AI Knowledge Documents'),('menu','5006','bn-BD','AI Knowledge Documents'),
  ('table','ai_knowledge_document','zh-CN','AI 知识文档'),('table','ai_knowledge_document','en-US','AI Knowledge Documents'),('table','ai_knowledge_document','pt-BR','AI Knowledge Documents'),('table','ai_knowledge_document','fr-FR','AI Knowledge Documents'),('table','ai_knowledge_document','ur-PK','AI Knowledge Documents'),('table','ai_knowledge_document','bn-BD','AI Knowledge Documents'),
  ('menu','5007','zh-CN','AI知识文档任务'),('menu','5007','en-US','AI Knowledge Document Job'),('menu','5007','pt-BR','AI Knowledge Document Job'),('menu','5007','fr-FR','AI Knowledge Document Job'),('menu','5007','ur-PK','AI Knowledge Document Job'),('menu','5007','bn-BD','AI Knowledge Document Job'),
  ('table','ai_knowledge_document_job','zh-CN','AI知识文档任务'),('table','ai_knowledge_document_job','en-US','AI Knowledge Document Job'),('table','ai_knowledge_document_job','pt-BR','AI Knowledge Document Job'),('table','ai_knowledge_document_job','fr-FR','AI Knowledge Document Job'),('table','ai_knowledge_document_job','ur-PK','AI Knowledge Document Job'),('table','ai_knowledge_document_job','bn-BD','AI Knowledge Document Job'),
  ('menu','5008','zh-CN','AI知识文档页面'),('menu','5008','en-US','AI Knowledge Document Page'),('menu','5008','pt-BR','AI Knowledge Document Page'),('menu','5008','fr-FR','AI Knowledge Document Page'),('menu','5008','ur-PK','AI Knowledge Document Page'),('menu','5008','bn-BD','AI Knowledge Document Page'),
  ('table','ai_knowledge_document_page','zh-CN','AI知识文档页面'),('table','ai_knowledge_document_page','en-US','AI Knowledge Document Page'),('table','ai_knowledge_document_page','pt-BR','AI Knowledge Document Page'),('table','ai_knowledge_document_page','fr-FR','AI Knowledge Document Page'),('table','ai_knowledge_document_page','ur-PK','AI Knowledge Document Page'),('table','ai_knowledge_document_page','bn-BD','AI Knowledge Document Page'),
  ('menu','5009','zh-CN','AIMCP市场工具'),('menu','5009','en-US','AI MCP Market Tool'),('menu','5009','pt-BR','AI MCP Market Tool'),('menu','5009','fr-FR','AI MCP Market Tool'),('menu','5009','ur-PK','AI MCP Market Tool'),('menu','5009','bn-BD','AI MCP Market Tool'),
  ('table','ai_mcp_market_tool','zh-CN','AIMCP市场工具'),('table','ai_mcp_market_tool','en-US','AI MCP Market Tool'),('table','ai_mcp_market_tool','pt-BR','AI MCP Market Tool'),('table','ai_mcp_market_tool','fr-FR','AI MCP Market Tool'),('table','ai_mcp_market_tool','ur-PK','AI MCP Market Tool'),('table','ai_mcp_market_tool','bn-BD','AI MCP Market Tool')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
