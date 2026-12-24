-- 072: Day 87 / Batch QC-ERP —— 质量与 ERP 补充目录（1 目录 + 4 个真实表页面 + 16 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (6700, '质量与 ERP 补充', 0, 120, '/qc-erp-extra', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'qcerpextra'),
  (6701, 'QC检验依据', 6700, 1, '/qc-erp-extra/inspect-basis', 'generic/qc_inspect_basis', NULL, 1, 0, 'C', '0', '0', 'qcerpextra:table:list', 'system', 103, 1, now(), 'qcerpextra'),
  (6702, 'QC委外IQC', 6700, 2, '/qc-erp-extra/subcontract-iqc', 'generic/qc_subcontract_iqc', NULL, 1, 0, 'C', '0', '0', 'qcerpextra:table:list', 'system', 103, 1, now(), 'qcerpextra'),
  (6703, 'ERP认证来源出生', 6700, 3, '/qc-erp-extra/certified-source-birth', 'generic/erp_certified_source_birth', NULL, 1, 0, 'C', '0', '0', 'qcerpextra:table:list', 'system', 103, 1, now(), 'qcerpextra'),
  (6704, 'ERP委外单据', 6700, 4, '/qc-erp-extra/subcontract-doc', 'generic/erp_subcontract_doc', NULL, 1, 0, 'C', '0', '0', 'qcerpextra:table:list', 'system', 103, 1, now(), 'qcerpextra')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (8301, '查询', 6701, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:query', '#', 103, 1, now(), 'button'),
  (8302, '新增', 6701, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:add', '#', 103, 1, now(), 'button'),
  (8303, '编辑', 6701, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:edit', '#', 103, 1, now(), 'button'),
  (8304, '删除', 6701, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:remove', '#', 103, 1, now(), 'button'),
  (8305, '查询', 6702, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:query', '#', 103, 1, now(), 'button'),
  (8306, '新增', 6702, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:add', '#', 103, 1, now(), 'button'),
  (8307, '编辑', 6702, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:edit', '#', 103, 1, now(), 'button'),
  (8308, '删除', 6702, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:remove', '#', 103, 1, now(), 'button'),
  (8309, '查询', 6703, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:query', '#', 103, 1, now(), 'button'),
  (8310, '新增', 6703, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:add', '#', 103, 1, now(), 'button'),
  (8311, '编辑', 6703, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:edit', '#', 103, 1, now(), 'button'),
  (8312, '删除', 6703, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:remove', '#', 103, 1, now(), 'button'),
  (8313, '查询', 6704, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:query', '#', 103, 1, now(), 'button'),
  (8314, '新增', 6704, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:add', '#', 103, 1, now(), 'button'),
  (8315, '编辑', 6704, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:edit', '#', 103, 1, now(), 'button'),
  (8316, '删除', 6704, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'qcerpextra:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,6700), (1,6701), (1,6702), (1,6703), (1,6704), (1,8301), (1,8302), (1,8303), (1,8304), (1,8305), (1,8306), (1,8307), (1,8308), (1,8309), (1,8310), (1,8311), (1,8312), (1,8313), (1,8314), (1,8315), (1,8316), (6,6700), (6,6701), (6,6702), (6,6703), (6,6704), (6,8301), (6,8302), (6,8303), (6,8304), (6,8305), (6,8306), (6,8307), (6,8308), (6,8309), (6,8310), (6,8311), (6,8312), (6,8313), (6,8314), (6,8315), (6,8316)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','6700','zh-CN','质量与 ERP 补充'),('menu','6700','en-US','QC & ERP Extra'),('menu','6700','pt-BR','QC & ERP Extra'),('menu','6700','fr-FR','QC & ERP Extra'),('menu','6700','ur-PK','QC اور ERP اضافی'),('menu','6700','bn-BD','QC & ERP Extra'),
  ('menu','6701','zh-CN','QC检验依据'),('menu','6701','en-US','QC Inspection Basis'),('menu','6701','pt-BR','QC Inspection Basis'),('menu','6701','fr-FR','QC Inspection Basis'),('menu','6701','ur-PK','QC معائنہ بنیاد'),('menu','6701','bn-BD','QC Inspection Basis'),
  ('table','qc_inspect_basis','zh-CN','QC检验依据'),('table','qc_inspect_basis','en-US','QC Inspection Basis'),('table','qc_inspect_basis','pt-BR','QC Inspection Basis'),('table','qc_inspect_basis','fr-FR','QC Inspection Basis'),('table','qc_inspect_basis','ur-PK','QC معائنہ بنیاد'),('table','qc_inspect_basis','bn-BD','QC Inspection Basis'),
  ('menu','6702','zh-CN','QC委外IQC'),('menu','6702','en-US','QC Subcontract IQC'),('menu','6702','pt-BR','QC Subcontract IQC'),('menu','6702','fr-FR','QC Subcontract IQC'),('menu','6702','ur-PK','QC Subcontract IQC'),('menu','6702','bn-BD','QC Subcontract IQC'),
  ('table','qc_subcontract_iqc','zh-CN','QC委外IQC'),('table','qc_subcontract_iqc','en-US','QC Subcontract IQC'),('table','qc_subcontract_iqc','pt-BR','QC Subcontract IQC'),('table','qc_subcontract_iqc','fr-FR','QC Subcontract IQC'),('table','qc_subcontract_iqc','ur-PK','QC Subcontract IQC'),('table','qc_subcontract_iqc','bn-BD','QC Subcontract IQC'),
  ('menu','6703','zh-CN','ERP认证来源出生'),('menu','6703','en-US','ERP Certified Source Birth'),('menu','6703','pt-BR','ERP Certified Source Birth'),('menu','6703','fr-FR','ERP Certified Source Birth'),('menu','6703','ur-PK','ERP Certified Source Birth'),('menu','6703','bn-BD','ERP Certified Source Birth'),
  ('table','erp_certified_source_birth','zh-CN','ERP认证来源出生'),('table','erp_certified_source_birth','en-US','ERP Certified Source Birth'),('table','erp_certified_source_birth','pt-BR','ERP Certified Source Birth'),('table','erp_certified_source_birth','fr-FR','ERP Certified Source Birth'),('table','erp_certified_source_birth','ur-PK','ERP Certified Source Birth'),('table','erp_certified_source_birth','bn-BD','ERP Certified Source Birth'),
  ('menu','6704','zh-CN','ERP委外单据'),('menu','6704','en-US','ERP Subcontract Doc'),('menu','6704','pt-BR','ERP Subcontract Doc'),('menu','6704','fr-FR','ERP Subcontract Doc'),('menu','6704','ur-PK','ERP Subcontract Doc'),('menu','6704','bn-BD','ERP Subcontract Doc'),
  ('table','erp_subcontract_doc','zh-CN','ERP委外单据'),('table','erp_subcontract_doc','en-US','ERP Subcontract Doc'),('table','erp_subcontract_doc','pt-BR','ERP Subcontract Doc'),('table','erp_subcontract_doc','fr-FR','ERP Subcontract Doc'),('table','erp_subcontract_doc','ur-PK','ERP Subcontract Doc'),('table','erp_subcontract_doc','bn-BD','ERP Subcontract Doc')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
