-- 028: Day 19 / Batch B-4 —— erp/wm 第四批页面与按钮权限种子：
-- 生产发料（/wm/production-issue）、生产入库（/wm/production-receipt）、批次台账（/wm/batch-ledger）。
-- 3 个页面（menu_id 925-927）+ 13 个按钮（menu_id 928-940）+ 菜单六语言词条（18 条）。全部幂等。
-- 注意：避开 Day 17 已占用的 890-902 按钮与 903-924（Day 18 页面/按钮）。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (925, '生产发料', 200, 38, '/wm/production-issue', 'erp/wm_production_issue/index', NULL, 1, 0, 'C', '0', '0', 'wm:productionissue:list', 'build', 103, 1, now(), 'Production Issue'),
  (926, '生产入库', 200, 39, '/wm/production-receipt', 'erp/wm_production_recpt/index', NULL, 1, 0, 'C', '0', '0', 'wm:productionrecpt:list', 'build', 103, 1, now(), 'Production Receipt'),
  (927, '批次台账', 200, 40, '/wm/batch-ledger', 'erp/wm_batch/index', NULL, 1, 0, 'C', '0', '0', 'wm:batch:list', 'build', 103, 1, now(), 'Batch Ledger')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (928, '新增生产发料', 925, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionissue:add', '#', 103, 1, now(), ''),
  (929, '编辑生产发料', 925, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionissue:edit', '#', 103, 1, now(), ''),
  (930, '删除生产发料', 925, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionissue:remove', '#', 103, 1, now(), ''),
  (931, '导出生产发料', 925, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionissue:export', '#', 103, 1, now(), ''),
  (932, '查看生产发料', 925, 5, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionissue:query', '#', 103, 1, now(), ''),
  (933, '新增生产入库', 926, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionrecpt:add', '#', 103, 1, now(), ''),
  (934, '编辑生产入库', 926, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionrecpt:edit', '#', 103, 1, now(), ''),
  (935, '删除生产入库', 926, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionrecpt:remove', '#', 103, 1, now(), ''),
  (936, '导出生产入库', 926, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionrecpt:export', '#', 103, 1, now(), ''),
  (937, '查看生产入库', 926, 5, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:productionrecpt:query', '#', 103, 1, now(), ''),
  (938, '查看批次台账', 927, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:batch:query', '#', 103, 1, now(), ''),
  (939, '导出批次台账', 927, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:batch:export', '#', 103, 1, now(), ''),
  (940, '移除批次（停用）', 927, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:batch:remove', '#', 103, 1, now(), '')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 925), (1, 926), (1, 927), (1, 928), (1, 929), (1, 930), (1, 931), (1, 932), (1, 933), (1, 934), (1, 935), (1, 936), (1, 937), (1, 938), (1, 939), (1, 940),
  (6, 925), (6, 926), (6, 927), (6, 928), (6, 929), (6, 930), (6, 931), (6, 932), (6, 933), (6, 934), (6, 935), (6, 936), (6, 937), (6, 938), (6, 939), (6, 940),
  (3, 925), (3, 926), (3, 927), (3, 928), (3, 929), (3, 930), (3, 931), (3, 932), (3, 933), (3, 934), (3, 935), (3, 936), (3, 937), (3, 938), (3, 939), (3, 940)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '925', 'zh-CN', '生产发料'),
  ('menu', '925', 'en-US', 'Production Issue'),
  ('menu', '925', 'pt-BR', 'Emissão de Produção'),
  ('menu', '925', 'fr-FR', 'Émission de production'),
  ('menu', '925', 'ur-PK', 'پروڈکشن ایشو'),
  ('menu', '925', 'bn-BD', 'উৎপাদন ইস্যু'),
  ('menu', '926', 'zh-CN', '生产入库'),
  ('menu', '926', 'en-US', 'Production Receipt'),
  ('menu', '926', 'pt-BR', 'Recebimento de Produção'),
  ('menu', '926', 'fr-FR', 'Réception de production'),
  ('menu', '926', 'ur-PK', 'پروڈکشن رسید'),
  ('menu', '926', 'bn-BD', 'উৎপাদন গ্রহণ'),
  ('menu', '927', 'zh-CN', '批次台账'),
  ('menu', '927', 'en-US', 'Batch Ledger'),
  ('menu', '927', 'pt-BR', 'Livro de Lotes'),
  ('menu', '927', 'fr-FR', 'Registre des lots'),
  ('menu', '927', 'ur-PK', 'بیچ لیجر'),
  ('menu', '927', 'bn-BD', 'ব্যাচ লেজার')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
