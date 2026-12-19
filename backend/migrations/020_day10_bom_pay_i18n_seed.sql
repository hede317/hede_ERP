-- 020: Day 10 —— BOM 多版本生效/替代料、支付退款按钮、pay.REFUNDED 状态词条、BOM 替代料表词条。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (826, '设为当前版本', 707, 6, '', '', NULL, 1, 0, 'F', '0', '0', 'prd:bom:activate', '', 103, 1, now(), 'button'),
  (827, '维护替代料', 707, 7, '', '', NULL, 1, 0, 'F', '0', '0', 'prd:bom:alternate', '', 103, 1, now(), 'button'),
  (828, '退款', 420, 7, '', '', NULL, 1, 0, 'F', '0', '0', 'pay:order:refund', '', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES (1, 826), (1, 827), (1, 828), (3, 826), (3, 827), (4, 828) ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '826', 'zh-CN', '设为当前版本'),
  ('menu', '826', 'en-US', 'Set Current Version'),
  ('menu', '826', 'pt-BR', 'Definir como Atual'),
  ('menu', '826', 'fr-FR', 'Définir comme version actuelle'),
  ('menu', '826', 'ur-PK', 'موجودہ ورژن بنائیں'),
  ('menu', '826', 'bn-BD', 'বর্তমান সংস্করণ করুন'),
  ('menu', '827', 'zh-CN', '维护替代料'),
  ('menu', '827', 'en-US', 'Manage Substitutes'),
  ('menu', '827', 'pt-BR', 'Gerenciar Substitutos'),
  ('menu', '827', 'fr-FR', 'Gérer les substituts'),
  ('menu', '827', 'ur-PK', 'متبادل مواد کا انتظام'),
  ('menu', '827', 'bn-BD', 'বিকল্প উপাদান ব্যবস্থাপনা'),
  ('menu', '828', 'zh-CN', '退款'),
  ('menu', '828', 'en-US', 'Refund'),
  ('menu', '828', 'pt-BR', 'Reembolso'),
  ('menu', '828', 'fr-FR', 'Remboursement'),
  ('menu', '828', 'ur-PK', 'رقم واپسی'),
  ('menu', '828', 'bn-BD', 'ফেরত'),
  ('status', 'pay.REFUNDED', 'zh-CN', '已退款'),
  ('status', 'pay.REFUNDED', 'en-US', 'Refunded'),
  ('status', 'pay.REFUNDED', 'pt-BR', 'Reembolsado'),
  ('status', 'pay.REFUNDED', 'fr-FR', 'Remboursé'),
  ('status', 'pay.REFUNDED', 'ur-PK', 'واپس شدہ'),
  ('status', 'pay.REFUNDED', 'bn-BD', 'ফেরত'),
  ('table', 'bd_bom_alternative', 'zh-CN', 'BOM 替代料'),
  ('table', 'bd_bom_alternative', 'en-US', 'BOM Alternatives'),
  ('table', 'bd_bom_alternative', 'pt-BR', 'Substitutos de BOM'),
  ('table', 'bd_bom_alternative', 'fr-FR', 'Substituts de nomenclature'),
  ('table', 'bd_bom_alternative', 'ur-PK', 'BOM متبادل'),
  ('table', 'bd_bom_alternative', 'bn-BD', 'BOM বিকল্প')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
