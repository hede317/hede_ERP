-- 019: Day 9 系统与安全收尾 —— 字段级权限表、第二租户种子、字段权限/在线用户/缓存监控菜单与按钮、六语言词条。全部幂等。

CREATE TABLE IF NOT EXISTS sys_field_perm (
  perm_id bigint PRIMARY KEY,
  tenant_id character varying(20) NOT NULL DEFAULT '000000',
  role_key character varying(100) NOT NULL,
  table_name character varying(64) NOT NULL,
  field_name character varying(64) NOT NULL,
  perm_type character varying(16) NOT NULL DEFAULT 'HIDDEN',
  remark character varying(500),
  create_by bigint,
  create_time timestamp with time zone DEFAULT CURRENT_TIMESTAMP,
  update_time timestamp with time zone DEFAULT CURRENT_TIMESTAMP,
  CONSTRAINT uq_sys_field_perm UNIQUE (tenant_id, role_key, table_name, field_name)
);
CREATE INDEX IF NOT EXISTS idx_sys_field_perm_table ON sys_field_perm (table_name);

-- 第二演示租户（100001）：独立管理员角色与账号，用于验证租户数据隔离（密码同 admin123）
INSERT INTO sys_tenant (id, tenant_id, contact_user_name, contact_phone, company_name, intro, status, del_flag, create_time)
VALUES (2, '100001', '租户二管理员', '', 'hede_ERP 租户二', '多租户隔离演示租户', '0', '0', now())
ON CONFLICT (id) DO NOTHING;
INSERT INTO sys_role (role_id, tenant_id, role_name, role_key, role_sort, data_scope, menu_check_strictly, dept_check_strictly, status, del_flag, create_time)
VALUES (6, '100001', '超级管理员', 'admin', 1, '1', 1, 1, '0', '0', now())
ON CONFLICT (role_id) DO NOTHING;
INSERT INTO sys_user (user_id, tenant_id, user_name, nick_name, user_type, email, phonenumber, sex, password, status, del_flag, create_dept, create_by, create_time, update_time)
SELECT 6, '100001', 't2admin', '租户二管理员', user_type, '', '', '0', password, '0', '0', 103, 1, now(), now()
FROM sys_user WHERE user_id = 1
ON CONFLICT (user_id) DO NOTHING;
INSERT INTO sys_user_role (user_id, role_id) VALUES (6, 6) ON CONFLICT DO NOTHING;

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (421, '字段权限', 400, 21, '/system/field-perms', 'system/field-perms', NULL, 1, 0, 'C', '0', '0', 'system:field:list', 'shield', 103, 1, now(), 'Field Permissions'),
  (422, '在线用户', 400, 22, '/system/online-users', 'system/online-users', NULL, 1, 0, 'C', '0', '0', 'system:online:list', 'users', 103, 1, now(), 'Online Users'),
  (423, '缓存监控', 400, 23, '/system/cache', 'system/cache', NULL, 1, 0, 'C', '0', '0', 'system:cache:list', 'system', 103, 1, now(), 'Cache Monitor')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = 'C', visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (821, '新增字段权限', 421, 1, '', '', NULL, 1, 0, 'F', '0', '0', 'system:field:add', '', 103, 1, now(), 'button'),
  (822, '编辑字段权限', 421, 2, '', '', NULL, 1, 0, 'F', '0', '0', 'system:field:edit', '', 103, 1, now(), 'button'),
  (823, '删除字段权限', 421, 3, '', '', NULL, 1, 0, 'F', '0', '0', 'system:field:delete', '', 103, 1, now(), 'button'),
  (824, '强制下线', 422, 1, '', '', NULL, 1, 0, 'F', '0', '0', 'system:online:force', '', 103, 1, now(), 'button'),
  (825, '清理缓存', 423, 1, '', '', NULL, 1, 0, 'F', '0', '0', 'system:cache:clear', '', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', status = '0', perms = EXCLUDED.perms, update_time = now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES (1, 421), (1, 422), (1, 423), (1, 821), (1, 822), (1, 823), (1, 824), (1, 825) ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '421', 'zh-CN', '字段权限'),
  ('menu', '421', 'en-US', 'Field Permissions'),
  ('menu', '421', 'pt-BR', 'Permissões de Campo'),
  ('menu', '421', 'fr-FR', 'Permissions de champ'),
  ('menu', '421', 'ur-PK', 'فیلڈ اجازات'),
  ('menu', '421', 'bn-BD', 'ফিল্ড অনুমতি'),
  ('menu', '422', 'zh-CN', '在线用户'),
  ('menu', '422', 'en-US', 'Online Users'),
  ('menu', '422', 'pt-BR', 'Usuários Online'),
  ('menu', '422', 'fr-FR', 'Utilisateurs en ligne'),
  ('menu', '422', 'ur-PK', 'آن لائن صارفین'),
  ('menu', '422', 'bn-BD', 'অনলাইন ব্যবহারকারী'),
  ('menu', '423', 'zh-CN', '缓存监控'),
  ('menu', '423', 'en-US', 'Cache Monitor'),
  ('menu', '423', 'pt-BR', 'Monitor de Cache'),
  ('menu', '423', 'fr-FR', 'Moniteur de cache'),
  ('menu', '423', 'ur-PK', 'کیشے مانیٹر'),
  ('menu', '423', 'bn-BD', 'ক্যাশে মনিটর'),
  ('menu', '821', 'zh-CN', '新增字段权限'),
  ('menu', '821', 'en-US', 'New Field Permission'),
  ('menu', '821', 'pt-BR', 'Nova Permissão de Campo'),
  ('menu', '821', 'fr-FR', 'Nouvelle permission de champ'),
  ('menu', '821', 'ur-PK', 'نئی فیلڈ اجازت'),
  ('menu', '821', 'bn-BD', 'নতুন ফিল্ড অনুমতি'),
  ('menu', '822', 'zh-CN', '编辑字段权限'),
  ('menu', '822', 'en-US', 'Edit Field Permission'),
  ('menu', '822', 'pt-BR', 'Editar Permissão de Campo'),
  ('menu', '822', 'fr-FR', 'Modifier la permission de champ'),
  ('menu', '822', 'ur-PK', 'فیلڈ اجازت میں ترمیم'),
  ('menu', '822', 'bn-BD', 'ফিল্ড অনুমতি সম্পাদনা'),
  ('menu', '823', 'zh-CN', '删除字段权限'),
  ('menu', '823', 'en-US', 'Delete Field Permission'),
  ('menu', '823', 'pt-BR', 'Excluir Permissão de Campo'),
  ('menu', '823', 'fr-FR', 'Supprimer la permission de champ'),
  ('menu', '823', 'ur-PK', 'فیلڈ اجازت حذف کریں'),
  ('menu', '823', 'bn-BD', 'ফিল্ড অনুমতি মুছুন'),
  ('menu', '824', 'zh-CN', '强制下线'),
  ('menu', '824', 'en-US', 'Force Logout'),
  ('menu', '824', 'pt-BR', 'Forçar Logout'),
  ('menu', '824', 'fr-FR', 'Déconnexion forcée'),
  ('menu', '824', 'ur-PK', 'زبردستی لاگ آؤٹ'),
  ('menu', '824', 'bn-BD', 'জোরপূর্বক লগআউট'),
  ('menu', '825', 'zh-CN', '清理缓存'),
  ('menu', '825', 'en-US', 'Clear Cache'),
  ('menu', '825', 'pt-BR', 'Limpar Cache'),
  ('menu', '825', 'fr-FR', 'Vider le cache'),
  ('menu', '825', 'ur-PK', 'کیشے صاف کریں'),
  ('menu', '825', 'bn-BD', 'ক্যাশে পরিষ্কার'),
  ('table', 'sys_field_perm', 'zh-CN', '字段级权限'),
  ('table', 'sys_field_perm', 'en-US', 'Field Permissions'),
  ('table', 'sys_field_perm', 'pt-BR', 'Permissões de Campo'),
  ('table', 'sys_field_perm', 'fr-FR', 'Permissions de champ'),
  ('table', 'sys_field_perm', 'ur-PK', 'فیلڈ اجازات'),
  ('table', 'sys_field_perm', 'bn-BD', 'ফিল্ড অনুমতি'),
  ('column', 'role_key', 'zh-CN', '角色标识'),
  ('column', 'role_key', 'en-US', 'Role Key'),
  ('column', 'role_key', 'pt-BR', 'Chave da Função'),
  ('column', 'role_key', 'fr-FR', 'Clé de rôle'),
  ('column', 'role_key', 'ur-PK', 'رول کی'),
  ('column', 'role_key', 'bn-BD', 'রোল কী'),
  ('column', 'table_name', 'zh-CN', '表名'),
  ('column', 'table_name', 'en-US', 'Table Name'),
  ('column', 'table_name', 'pt-BR', 'Nome da Tabela'),
  ('column', 'table_name', 'fr-FR', 'Nom de table'),
  ('column', 'table_name', 'ur-PK', 'ٹیبل نام'),
  ('column', 'table_name', 'bn-BD', 'টেবিলের নাম'),
  ('column', 'field_name', 'zh-CN', '字段名'),
  ('column', 'field_name', 'en-US', 'Field Name'),
  ('column', 'field_name', 'pt-BR', 'Nome do Campo'),
  ('column', 'field_name', 'fr-FR', 'Nom de champ'),
  ('column', 'field_name', 'ur-PK', 'فیلڈ نام'),
  ('column', 'field_name', 'bn-BD', 'ফিল্ডের নাম'),
  ('column', 'perm_type', 'zh-CN', '权限类型'),
  ('column', 'perm_type', 'en-US', 'Permission Type'),
  ('column', 'perm_type', 'pt-BR', 'Tipo de Permissão'),
  ('column', 'perm_type', 'fr-FR', 'Type de permission'),
  ('column', 'perm_type', 'ur-PK', 'اجازت کی قسم'),
  ('column', 'perm_type', 'bn-BD', 'অনুমতির ধরন')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
