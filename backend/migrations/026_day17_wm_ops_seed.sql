-- 026: Day 17 / Batch B-2 —— erp/wm 仓储第二批前端页面与按钮权限种子：
-- 盘点计划（/wm/stocktaking）、库存对账（/wm/reconciliation）、库存估值（/wm/valuation）、
-- 退料管理（/wm/material-return）、上料交接（/wm/handover）、追溯审计（/wm/trace-audit）。
-- 6 个页面（menu_id 882-887）+ 13 个按钮（menu_id 890-902）+ 菜单六语言词条（36 条）。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (882, '盘点计划', 200, 30, '/wm/stocktaking', 'erp/wm_stocktaking/index', NULL, 1, 0, 'C', '0', '0', 'wm:stocktaking:list', 'build', 103, 1, now(), 'Stocktaking Plans'),
  (883, '库存对账', 200, 31, '/wm/reconciliation', 'erp/wm_reconciliation/index', NULL, 1, 0, 'C', '0', '0', 'wm:reconciliation:list', 'build', 103, 1, now(), 'Stock Reconciliation'),
  (884, '库存估值', 200, 32, '/wm/valuation', 'erp/wm_valuation/index', NULL, 1, 0, 'C', '0', '0', 'wm:valuation:list', 'build', 103, 1, now(), 'Inventory Valuation'),
  (885, '退料管理', 200, 33, '/wm/material-return', 'erp/wm_return/index', NULL, 1, 0, 'C', '0', '0', 'wm:materialReturn:list', 'build', 103, 1, now(), 'Material Returns'),
  (886, '上料交接', 200, 34, '/wm/handover', 'erp/wm_handover/index', NULL, 1, 0, 'C', '0', '0', 'wm:materialHandover:list', 'build', 103, 1, now(), 'Material Handover'),
  (887, '追溯审计', 200, 35, '/wm/trace-audit', 'erp/wm_trace_audit/index', NULL, 1, 0, 'C', '0', '0', 'wm:trace:query', 'build', 103, 1, now(), 'Trace Audit')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (890, '新增盘点计划', 882, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:stocktaking:add', '#', 103, 1, now(), ''),
  (891, '编辑盘点计划', 882, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:stocktaking:edit', '#', 103, 1, now(), ''),
  (892, '删除盘点计划', 882, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:stocktaking:remove', '#', 103, 1, now(), ''),
  (893, '导出盘点计划', 882, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:stocktaking:export', '#', 103, 1, now(), ''),
  (894, '复盘', 882, 5, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:stocktaking:recount', '#', 103, 1, now(), ''),
  (895, '导出对账明细', 883, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:reconciliation:export', '#', 103, 1, now(), ''),
  (896, '执行对账', 883, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:reconciliation:edit', '#', 103, 1, now(), ''),
  (897, '删除对账明细', 883, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:reconciliation:remove', '#', 103, 1, now(), ''),
  (898, '导出估值', 884, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:valuation:export', '#', 103, 1, now(), ''),
  (899, '新增退料单', 885, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:materialReturn:add', '#', 103, 1, now(), ''),
  (900, '质量放行', 885, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:materialReturn:qualityRelease', '#', 103, 1, now(), ''),
  (901, '新增交接单', 886, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:materialHandover:add', '#', 103, 1, now(), ''),
  (902, '发起追溯审计', 887, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'wm:trace:audit', '#', 103, 1, now(), '')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1, 882), (1, 883), (1, 884), (1, 885), (1, 886), (1, 887),
  (1, 890), (1, 891), (1, 892), (1, 893), (1, 894), (1, 895), (1, 896), (1, 897), (1, 898), (1, 899), (1, 900), (1, 901), (1, 902),
  (6, 882), (6, 883), (6, 884), (6, 885), (6, 886), (6, 887),
  (6, 890), (6, 891), (6, 892), (6, 893), (6, 894), (6, 895), (6, 896), (6, 897), (6, 898), (6, 899), (6, 900), (6, 901), (6, 902),
  (3, 882), (3, 883), (3, 884), (3, 885), (3, 886), (3, 887),
  (3, 890), (3, 891), (3, 892), (3, 893), (3, 894), (3, 895), (3, 896), (3, 897), (3, 898), (3, 899), (3, 900), (3, 901), (3, 902)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '882', 'zh-CN', '盘点计划'),
  ('menu', '882', 'en-US', 'Stocktaking Plans'),
  ('menu', '882', 'pt-BR', 'Planos de Inventário'),
  ('menu', '882', 'fr-FR', 'Plans d''inventaire'),
  ('menu', '882', 'ur-PK', 'انوینٹری منصوبہ'),
  ('menu', '882', 'bn-BD', 'ইনভেন্টরি পরিকল্পনা'),
  ('menu', '883', 'zh-CN', '库存对账'),
  ('menu', '883', 'en-US', 'Stock Reconciliation'),
  ('menu', '883', 'pt-BR', 'Conciliação de Estoque'),
  ('menu', '883', 'fr-FR', 'Rapprochement de stock'),
  ('menu', '883', 'ur-PK', 'اسٹاک مصالحت'),
  ('menu', '883', 'bn-BD', 'স্টক পুনর্মিলন'),
  ('menu', '884', 'zh-CN', '库存估值'),
  ('menu', '884', 'en-US', 'Inventory Valuation'),
  ('menu', '884', 'pt-BR', 'Avaliação de Estoque'),
  ('menu', '884', 'fr-FR', 'Valorisation du stock'),
  ('menu', '884', 'ur-PK', 'اسٹاک تشخیص'),
  ('menu', '884', 'bn-BD', 'স্টক মূল্যায়ন'),
  ('menu', '885', 'zh-CN', '退料管理'),
  ('menu', '885', 'en-US', 'Material Returns'),
  ('menu', '885', 'pt-BR', 'Devoluções de Material'),
  ('menu', '885', 'fr-FR', 'Retours de matériaux'),
  ('menu', '885', 'ur-PK', 'مٹیریل واپسی'),
  ('menu', '885', 'bn-BD', 'উপাদান ফেরত'),
  ('menu', '886', 'zh-CN', '上料交接'),
  ('menu', '886', 'en-US', 'Material Handover'),
  ('menu', '886', 'pt-BR', 'Handover de Material'),
  ('menu', '886', 'fr-FR', 'Remise de matériaux'),
  ('menu', '886', 'ur-PK', 'مٹیریل حوالگی'),
  ('menu', '886', 'bn-BD', 'উপাদান হস্তান্তর'),
  ('menu', '887', 'zh-CN', '追溯审计'),
  ('menu', '887', 'en-US', 'Trace Audit'),
  ('menu', '887', 'pt-BR', 'Auditoria de Rastreabilidade'),
  ('menu', '887', 'fr-FR', 'Audit de traçabilité'),
  ('menu', '887', 'ur-PK', 'ٹریس آڈٹ'),
  ('menu', '887', 'bn-BD', 'ট্রেস অডিট')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
