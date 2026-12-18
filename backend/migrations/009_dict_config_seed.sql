-- 009: Wave 0 收尾 —— 字典管理 / 参数管理菜单与按钮权限、六语言词条、示例字典与参数种子。全部幂等。

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (408, '字典管理', 400, 8, '/system/dicts', 'system/dicts', NULL, 1, 0, 'C', '0', '0', 'system:dict:list', 'book', 103, 1, now(), 'Dictionaries'),
  (409, '参数管理', 400, 9, '/system/configs', 'system/configs', NULL, 1, 0, 'C', '0', '0', 'system:config:list', 'sliders', 103, 1, now(), 'Parameters')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, path = EXCLUDED.path, component = EXCLUDED.component, menu_type = EXCLUDED.menu_type, visible = '0', status = '0', perms = EXCLUDED.perms, icon = EXCLUDED.icon, update_time = now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (561, '新增字典', 408, 1, '', '', NULL, 1, 0, 'F', '0', '0', 'system:dict:add', '', 103, 1, now(), 'button'),
  (562, '编辑字典', 408, 2, '', '', NULL, 1, 0, 'F', '0', '0', 'system:dict:edit', '', 103, 1, now(), 'button'),
  (563, '删除字典', 408, 3, '', '', NULL, 1, 0, 'F', '0', '0', 'system:dict:delete', '', 103, 1, now(), 'button'),
  (564, '新增参数', 409, 4, '', '', NULL, 1, 0, 'F', '0', '0', 'system:config:add', '', 103, 1, now(), 'button'),
  (565, '编辑参数', 409, 5, '', '', NULL, 1, 0, 'F', '0', '0', 'system:config:edit', '', 103, 1, now(), 'button'),
  (566, '删除参数', 409, 6, '', '', NULL, 1, 0, 'F', '0', '0', 'system:config:delete', '', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name = EXCLUDED.menu_name, parent_id = EXCLUDED.parent_id, order_num = EXCLUDED.order_num, menu_type = 'F', status = '0', perms = EXCLUDED.perms, update_time = now();

-- 管理员授权（新增页面与按钮）
INSERT INTO sys_role_menu (role_id, menu_id) VALUES (1, 408), (1, 409), (1, 561), (1, 562), (1, 563), (1, 564), (1, 565), (1, 566) ON CONFLICT DO NOTHING;

-- 六语言词条
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu', '408', 'zh-CN', '字典管理'),
  ('menu', '408', 'en-US', 'Dictionaries'),
  ('menu', '408', 'pt-BR', 'Dicionários'),
  ('menu', '408', 'fr-FR', 'Dictionnaires'),
  ('menu', '408', 'ur-PK', 'ڈکشنریاں'),
  ('menu', '408', 'bn-BD', 'অভিধান'),
  ('menu', '409', 'zh-CN', '参数管理'),
  ('menu', '409', 'en-US', 'Parameters'),
  ('menu', '409', 'pt-BR', 'Parâmetros'),
  ('menu', '409', 'fr-FR', 'Paramètres'),
  ('menu', '409', 'ur-PK', 'پیرامیٹرز'),
  ('menu', '409', 'bn-BD', 'প্যারামিটার'),
  ('menu', '561', 'zh-CN', '新增字典'),
  ('menu', '561', 'en-US', 'New Dictionary'),
  ('menu', '561', 'pt-BR', 'Novo Dicionário'),
  ('menu', '561', 'fr-FR', 'Nouveau dictionnaire'),
  ('menu', '561', 'ur-PK', 'نئی ڈکشنری'),
  ('menu', '561', 'bn-BD', 'নতুন অভিধান'),
  ('menu', '562', 'zh-CN', '编辑字典'),
  ('menu', '562', 'en-US', 'Edit Dictionary'),
  ('menu', '562', 'pt-BR', 'Editar Dicionário'),
  ('menu', '562', 'fr-FR', 'Modifier le dictionnaire'),
  ('menu', '562', 'ur-PK', 'ڈکشنری میں ترمیم'),
  ('menu', '562', 'bn-BD', 'অভিধান সম্পাদনা'),
  ('menu', '563', 'zh-CN', '删除字典'),
  ('menu', '563', 'en-US', 'Delete Dictionary'),
  ('menu', '563', 'pt-BR', 'Excluir Dicionário'),
  ('menu', '563', 'fr-FR', 'Supprimer le dictionnaire'),
  ('menu', '563', 'ur-PK', 'ڈکشنری حذف کریں'),
  ('menu', '563', 'bn-BD', 'অভিধান মুছুন'),
  ('menu', '564', 'zh-CN', '新增参数'),
  ('menu', '564', 'en-US', 'New Parameter'),
  ('menu', '564', 'pt-BR', 'Novo Parâmetro'),
  ('menu', '564', 'fr-FR', 'Nouveau paramètre'),
  ('menu', '564', 'ur-PK', 'نیا پیرامیٹر'),
  ('menu', '564', 'bn-BD', 'নতুন প্যারামিটার'),
  ('menu', '565', 'zh-CN', '编辑参数'),
  ('menu', '565', 'en-US', 'Edit Parameter'),
  ('menu', '565', 'pt-BR', 'Editar Parâmetro'),
  ('menu', '565', 'fr-FR', 'Modifier le paramètre'),
  ('menu', '565', 'ur-PK', 'پیرامیٹر میں ترمیم'),
  ('menu', '565', 'bn-BD', 'প্যারামিটার সম্পাদনা'),
  ('menu', '566', 'zh-CN', '删除参数'),
  ('menu', '566', 'en-US', 'Delete Parameter'),
  ('menu', '566', 'pt-BR', 'Excluir Parâmetro'),
  ('menu', '566', 'fr-FR', 'Supprimer le paramètre'),
  ('menu', '566', 'ur-PK', 'پیرامیٹر حذف کریں'),
  ('menu', '566', 'bn-BD', 'প্যারামিটার মুছুন'),
  ('table', 'sys_dict_type', 'zh-CN', '字典类型'),
  ('table', 'sys_dict_type', 'en-US', 'Dictionary Types'),
  ('table', 'sys_dict_type', 'pt-BR', 'Tipos de Dicionário'),
  ('table', 'sys_dict_type', 'fr-FR', 'Types de dictionnaire'),
  ('table', 'sys_dict_type', 'ur-PK', 'ڈکشنری کی اقسام'),
  ('table', 'sys_dict_type', 'bn-BD', 'অভিধানের ধরন'),
  ('table', 'sys_dict_data', 'zh-CN', '字典数据'),
  ('table', 'sys_dict_data', 'en-US', 'Dictionary Data'),
  ('table', 'sys_dict_data', 'pt-BR', 'Dados de Dicionário'),
  ('table', 'sys_dict_data', 'fr-FR', 'Données de dictionnaire'),
  ('table', 'sys_dict_data', 'ur-PK', 'ڈکشنری ڈیٹا'),
  ('table', 'sys_dict_data', 'bn-BD', 'অভিধানের ডেটা'),
  ('table', 'sys_config', 'zh-CN', '参数设置'),
  ('table', 'sys_config', 'en-US', 'Parameters'),
  ('table', 'sys_config', 'pt-BR', 'Parâmetros'),
  ('table', 'sys_config', 'fr-FR', 'Paramètres'),
  ('table', 'sys_config', 'ur-PK', 'پیرامیٹرز'),
  ('table', 'sys_config', 'bn-BD', 'প্যারামিটার'),
  ('column', 'dict_name', 'zh-CN', '字典名称'),
  ('column', 'dict_name', 'en-US', 'Dictionary Name'),
  ('column', 'dict_name', 'pt-BR', 'Nome do Dicionário'),
  ('column', 'dict_name', 'fr-FR', 'Nom du dictionnaire'),
  ('column', 'dict_name', 'ur-PK', 'ڈکشنری کا نام'),
  ('column', 'dict_name', 'bn-BD', 'অভিধানের নাম'),
  ('column', 'dict_type', 'zh-CN', '字典类型'),
  ('column', 'dict_type', 'en-US', 'Dictionary Type'),
  ('column', 'dict_type', 'pt-BR', 'Tipo de Dicionário'),
  ('column', 'dict_type', 'fr-FR', 'Type de dictionnaire'),
  ('column', 'dict_type', 'ur-PK', 'ڈکشنری کی قسم'),
  ('column', 'dict_type', 'bn-BD', 'অভিধানের ধরন'),
  ('column', 'dict_label', 'zh-CN', '字典标签'),
  ('column', 'dict_label', 'en-US', 'Label'),
  ('column', 'dict_label', 'pt-BR', 'Rótulo'),
  ('column', 'dict_label', 'fr-FR', 'Libellé'),
  ('column', 'dict_label', 'ur-PK', 'لیبل'),
  ('column', 'dict_label', 'bn-BD', 'লেবেল'),
  ('column', 'dict_value', 'zh-CN', '字典键值'),
  ('column', 'dict_value', 'en-US', 'Value'),
  ('column', 'dict_value', 'pt-BR', 'Valor'),
  ('column', 'dict_value', 'fr-FR', 'Valeur'),
  ('column', 'dict_value', 'ur-PK', 'ویلیو'),
  ('column', 'dict_value', 'bn-BD', 'মান'),
  ('column', 'config_name', 'zh-CN', '参数名称'),
  ('column', 'config_name', 'en-US', 'Parameter Name'),
  ('column', 'config_name', 'pt-BR', 'Nome do Parâmetro'),
  ('column', 'config_name', 'fr-FR', 'Nom du paramètre'),
  ('column', 'config_name', 'ur-PK', 'پیرامیٹر کا نام'),
  ('column', 'config_name', 'bn-BD', 'প্যারামিটারের নাম'),
  ('column', 'config_key', 'zh-CN', '参数键'),
  ('column', 'config_key', 'en-US', 'Parameter Key'),
  ('column', 'config_key', 'pt-BR', 'Chave do Parâmetro'),
  ('column', 'config_key', 'fr-FR', 'Clé du paramètre'),
  ('column', 'config_key', 'ur-PK', 'پیرامیٹر کی کلید'),
  ('column', 'config_key', 'bn-BD', 'প্যারামিটারের কী'),
  ('column', 'config_value', 'zh-CN', '参数值'),
  ('column', 'config_value', 'en-US', 'Parameter Value'),
  ('column', 'config_value', 'pt-BR', 'Valor do Parâmetro'),
  ('column', 'config_value', 'fr-FR', 'Valeur du paramètre'),
  ('column', 'config_value', 'ur-PK', 'پیرامیٹر کی ویلیو'),
  ('column', 'config_value', 'bn-BD', 'প্যারামিটারের মান')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;

-- 示例字典类型与字典数据
INSERT INTO sys_dict_type (dict_id, tenant_id, dict_name, dict_type, create_dept, create_by, create_time, remark) VALUES
  (1, '000000', '系统开关', 'sys_normal_disable', 103, 1, now(), '用户/角色/菜单等启用状态'),
  (2, '000000', '系统是否', 'sys_yes_no', 103, 1, now(), '通用是否字典'),
  (3, '000000', '结算方式', 'erp_receipt_type', 103, 1, now(), '收付款单结算方式')
ON CONFLICT (dict_id) DO NOTHING;
INSERT INTO sys_dict_data (dict_code, tenant_id, dict_sort, dict_label, dict_value, dict_type, css_class, list_class, is_default, create_dept, create_by, create_time, remark) VALUES
  (1, '000000', 1, '正常', '0', 'sys_normal_disable', '', 'primary', 'Y', 103, 1, now(), NULL),
  (2, '000000', 2, '停用', '1', 'sys_normal_disable', '', 'danger', 'N', 103, 1, now(), NULL),
  (3, '000000', 1, '是', 'Y', 'sys_yes_no', '', 'primary', 'Y', 103, 1, now(), NULL),
  (4, '000000', 2, '否', 'N', 'sys_yes_no', '', 'info', 'N', 103, 1, now(), NULL),
  (5, '000000', 1, '银行', 'BANK', 'erp_receipt_type', '', 'primary', 'Y', 103, 1, now(), NULL),
  (6, '000000', 2, '现金', 'CASH', 'erp_receipt_type', '', 'success', 'N', 103, 1, now(), NULL)
ON CONFLICT (dict_code) DO NOTHING;

-- 示例系统参数
INSERT INTO sys_config (config_id, tenant_id, config_name, config_key, config_value, config_type, create_dept, create_by, create_time, remark) VALUES
  (1, '000000', '站点名称', 'system.site.name', 'hede_ERP', 'Y', 103, 1, now(), '页面与文档显示名称'),
  (2, '000000', '默认语言', 'system.default.locale', 'zh-CN', 'Y', 103, 1, now(), '新用户默认界面语言'),
  (3, '000000', '分页条数', 'system.page.size', '10', 'N', 103, 1, now(), '列表默认每页条数')
ON CONFLICT (config_id) DO NOTHING;
