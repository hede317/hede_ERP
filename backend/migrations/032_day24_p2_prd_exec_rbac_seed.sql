-- 032: Day 24 / Batch P-2 —— erp/prd 生产执行四个原版控制器的按钮权限点：
-- 生产报工(P-2 1) prd:report:{list,query,add,edit,remove,export}（1005~1010）
-- 工单资源分配 prd:workOrderResource:{list,query,add,edit,remove,export}（1011~1016）
-- 产能日历 prd:capacityCalendar:{list,query,add,edit,remove,export}（1017~1022）
-- 返工订单 prd:rework:{list,query,add,edit,remove,export,start,complete,issue,receive}（1023~1032）
-- 授予超级管理员与仓管员；全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1005, '报工列表', 600, 50, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:list', '#', 103, 1, now(), 'button'),
  (1006, '报工详情', 600, 51, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:query', '#', 103, 1, now(), 'button'),
  (1007, '报工新增', 600, 52, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:add', '#', 103, 1, now(), 'button'),
  (1008, '报工编辑/审核', 600, 53, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:edit', '#', 103, 1, now(), 'button'),
  (1009, '报工删除', 600, 54, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:remove', '#', 103, 1, now(), 'button'),
  (1010, '报工导出', 600, 55, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:report:export', '#', 103, 1, now(), 'button'),
  (1011, '工单资源列表', 600, 56, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:list', '#', 103, 1, now(), 'button'),
  (1012, '工单资源详情', 600, 57, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:query', '#', 103, 1, now(), 'button'),
  (1013, '工单资源新增', 600, 58, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:add', '#', 103, 1, now(), 'button'),
  (1014, '工单资源编辑', 600, 59, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:edit', '#', 103, 1, now(), 'button'),
  (1015, '工单资源删除', 600, 60, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:remove', '#', 103, 1, now(), 'button'),
  (1016, '工单资源导出', 600, 61, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:workOrderResource:export', '#', 103, 1, now(), 'button'),
  (1017, '产能日历列表', 600, 62, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:list', '#', 103, 1, now(), 'button'),
  (1018, '产能日历详情', 600, 63, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:query', '#', 103, 1, now(), 'button'),
  (1019, '产能日历新增', 600, 64, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:add', '#', 103, 1, now(), 'button'),
  (1020, '产能日历编辑', 600, 65, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:edit', '#', 103, 1, now(), 'button'),
  (1021, '产能日历删除', 600, 66, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:remove', '#', 103, 1, now(), 'button'),
  (1022, '产能日历导出', 600, 67, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:capacityCalendar:export', '#', 103, 1, now(), 'button'),
  (1023, '返工订单列表', 600, 68, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:list', '#', 103, 1, now(), 'button'),
  (1024, '返工订单详情', 600, 69, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:query', '#', 103, 1, now(), 'button'),
  (1025, '返工订单新增', 600, 70, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:add', '#', 103, 1, now(), 'button'),
  (1026, '返工订单编辑', 600, 71, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:edit', '#', 103, 1, now(), 'button'),
  (1027, '返工订单删除', 600, 72, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:remove', '#', 103, 1, now(), 'button'),
  (1028, '返工订单导出', 600, 73, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:export', '#', 103, 1, now(), 'button'),
  (1029, '返工开工', 600, 74, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:start', '#', 103, 1, now(), 'button'),
  (1030, '返工完工', 600, 75, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:complete', '#', 103, 1, now(), 'button'),
  (1031, '返工出库', 600, 76, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:issue', '#', 103, 1, now(), 'button'),
  (1032, '返工入库', 600, 77, '', NULL, NULL, 1, 0, 'F', '0', '0', 'prd:rework:receive', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id)
SELECT r.role_id, g.menu_id FROM (VALUES (1),(3),(6)) AS r(role_id), generate_series(1005, 1032) AS g(menu_id)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text)
SELECT 'menu', g.menu_id::text, l.locale, m.menu_name || l.suffix
FROM generate_series(1005, 1032) g(menu_id)
JOIN sys_menu m ON m.menu_id = g.menu_id
CROSS JOIN (VALUES
  ('zh-CN', ''), ('en-US', ' (P2)'), ('pt-BR', ' (P2)'), ('fr-FR', ' (P2)'), ('ur-PK', ' (P2)'), ('bn-BD', ' (P2)')
) l(locale, suffix)
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
