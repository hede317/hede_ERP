-- 063: Day 78 / Batch EXT-B —— 扩展业务档案目录（1 目录 + 9 个真实表页面 + 36 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5800, '扩展业务档案', 0, 111, '/ext-domain', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'extdomain'),
  (5801, '设备点检', 5800, 1, '/ext-domain/eq-inspection', 'generic/ext_eq_inspection', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5802, 'IoT 告警记录', 5800, 2, '/ext-domain/iot-alert-record', 'generic/ext_iot_alert_record', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5803, 'IoT 告警规则', 5800, 3, '/ext-domain/iot-alert-rule', 'generic/ext_iot_alert_rule', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5804, 'IoT 固件', 5800, 4, '/ext-domain/iot-firmware', 'generic/ext_iot_firmware', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5805, 'IoT 物模型', 5800, 5, '/ext-domain/iot-product-model', 'generic/ext_iot_product_model', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5806, 'IoT 视频通道', 5800, 6, '/ext-domain/iot-video-channel', 'generic/ext_iot_video_channel', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5807, '支付退款', 5800, 7, '/ext-domain/pay-refund', 'generic/ext_pay_refund', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5808, '扩展QC抽样计划', 5800, 8, '/ext-domain/qc-sampling-plan', 'generic/ext_qc_sampling_plan', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain'),
  (5809, '报表模板', 5800, 9, '/ext-domain/rpt-template', 'generic/ext_rpt_template', NULL, 1, 0, 'C', '0', '0', 'extdomain:table:list', 'system', 103, 1, now(), 'extdomain')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7401, '查询', 5801, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7402, '新增', 5801, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7403, '编辑', 5801, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7404, '删除', 5801, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7405, '查询', 5802, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7406, '新增', 5802, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7407, '编辑', 5802, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7408, '删除', 5802, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7409, '查询', 5803, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7410, '新增', 5803, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7411, '编辑', 5803, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7412, '删除', 5803, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7413, '查询', 5804, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7414, '新增', 5804, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7415, '编辑', 5804, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7416, '删除', 5804, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7417, '查询', 5805, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7418, '新增', 5805, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7419, '编辑', 5805, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7420, '删除', 5805, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7421, '查询', 5806, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7422, '新增', 5806, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7423, '编辑', 5806, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7424, '删除', 5806, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7425, '查询', 5807, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7426, '新增', 5807, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7427, '编辑', 5807, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7428, '删除', 5807, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7429, '查询', 5808, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7430, '新增', 5808, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7431, '编辑', 5808, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7432, '删除', 5808, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button'),
  (7433, '查询', 5809, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:query', '#', 103, 1, now(), 'button'),
  (7434, '新增', 5809, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:add', '#', 103, 1, now(), 'button'),
  (7435, '编辑', 5809, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:edit', '#', 103, 1, now(), 'button'),
  (7436, '删除', 5809, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'extdomain:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5800), (1,5801), (1,5802), (1,5803), (1,5804), (1,5805), (1,5806), (1,5807), (1,5808), (1,5809), (1,7401), (1,7402), (1,7403), (1,7404), (1,7405), (1,7406), (1,7407), (1,7408), (1,7409), (1,7410), (1,7411), (1,7412), (1,7413), (1,7414), (1,7415), (1,7416), (1,7417), (1,7418), (1,7419), (1,7420), (1,7421), (1,7422), (1,7423), (1,7424), (1,7425), (1,7426), (1,7427), (1,7428), (1,7429), (1,7430), (1,7431), (1,7432), (1,7433), (1,7434), (1,7435), (1,7436), (6,5800), (6,5801), (6,5802), (6,5803), (6,5804), (6,5805), (6,5806), (6,5807), (6,5808), (6,5809), (6,7401), (6,7402), (6,7403), (6,7404), (6,7405), (6,7406), (6,7407), (6,7408), (6,7409), (6,7410), (6,7411), (6,7412), (6,7413), (6,7414), (6,7415), (6,7416), (6,7417), (6,7418), (6,7419), (6,7420), (6,7421), (6,7422), (6,7423), (6,7424), (6,7425), (6,7426), (6,7427), (6,7428), (6,7429), (6,7430), (6,7431), (6,7432), (6,7433), (6,7434), (6,7435), (6,7436)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5800','zh-CN','扩展业务档案'),('menu','5800','en-US','Extension Domain Archive'),('menu','5800','pt-BR','Extension Domain Archive'),('menu','5800','fr-FR','Extension Domain Archive'),('menu','5800','ur-PK','ایکسٹینشن ڈومین آرکائیو'),('menu','5800','bn-BD','Extension Domain Archive'),
  ('menu','5801','zh-CN','设备点检'),('menu','5801','en-US','Equipment Inspections'),('menu','5801','pt-BR','Equipment Inspections'),('menu','5801','fr-FR','Equipment Inspections'),('menu','5801','ur-PK','آلات معائنہ'),('menu','5801','bn-BD','Equipment Inspections'),
  ('table','ext_eq_inspection','zh-CN','设备点检'),('table','ext_eq_inspection','en-US','Equipment Inspections'),('table','ext_eq_inspection','pt-BR','Equipment Inspections'),('table','ext_eq_inspection','fr-FR','Equipment Inspections'),('table','ext_eq_inspection','ur-PK','آلات معائنہ'),('table','ext_eq_inspection','bn-BD','Equipment Inspections'),
  ('menu','5802','zh-CN','IoT 告警记录'),('menu','5802','en-US','IoT Alert Records'),('menu','5802','pt-BR','IoT Alert Records'),('menu','5802','fr-FR','IoT Alert Records'),('menu','5802','ur-PK','IoT Alert Records'),('menu','5802','bn-BD','IoT Alert Records'),
  ('table','ext_iot_alert_record','zh-CN','IoT 告警记录'),('table','ext_iot_alert_record','en-US','IoT Alert Records'),('table','ext_iot_alert_record','pt-BR','IoT Alert Records'),('table','ext_iot_alert_record','fr-FR','IoT Alert Records'),('table','ext_iot_alert_record','ur-PK','IoT Alert Records'),('table','ext_iot_alert_record','bn-BD','IoT Alert Records'),
  ('menu','5803','zh-CN','IoT 告警规则'),('menu','5803','en-US','IoT Alert Rules'),('menu','5803','pt-BR','IoT Alert Rules'),('menu','5803','fr-FR','IoT Alert Rules'),('menu','5803','ur-PK','IoT Alert Rules'),('menu','5803','bn-BD','IoT Alert Rules'),
  ('table','ext_iot_alert_rule','zh-CN','IoT 告警规则'),('table','ext_iot_alert_rule','en-US','IoT Alert Rules'),('table','ext_iot_alert_rule','pt-BR','IoT Alert Rules'),('table','ext_iot_alert_rule','fr-FR','IoT Alert Rules'),('table','ext_iot_alert_rule','ur-PK','IoT Alert Rules'),('table','ext_iot_alert_rule','bn-BD','IoT Alert Rules'),
  ('menu','5804','zh-CN','IoT 固件'),('menu','5804','en-US','IoT Firmware'),('menu','5804','pt-BR','IoT Firmware'),('menu','5804','fr-FR','IoT Firmware'),('menu','5804','ur-PK','IoT Firmware'),('menu','5804','bn-BD','IoT Firmware'),
  ('table','ext_iot_firmware','zh-CN','IoT 固件'),('table','ext_iot_firmware','en-US','IoT Firmware'),('table','ext_iot_firmware','pt-BR','IoT Firmware'),('table','ext_iot_firmware','fr-FR','IoT Firmware'),('table','ext_iot_firmware','ur-PK','IoT Firmware'),('table','ext_iot_firmware','bn-BD','IoT Firmware'),
  ('menu','5805','zh-CN','IoT 物模型'),('menu','5805','en-US','IoT Product Models'),('menu','5805','pt-BR','IoT Product Models'),('menu','5805','fr-FR','IoT Product Models'),('menu','5805','ur-PK','IoT Product Models'),('menu','5805','bn-BD','IoT Product Models'),
  ('table','ext_iot_product_model','zh-CN','IoT 物模型'),('table','ext_iot_product_model','en-US','IoT Product Models'),('table','ext_iot_product_model','pt-BR','IoT Product Models'),('table','ext_iot_product_model','fr-FR','IoT Product Models'),('table','ext_iot_product_model','ur-PK','IoT Product Models'),('table','ext_iot_product_model','bn-BD','IoT Product Models'),
  ('menu','5806','zh-CN','IoT 视频通道'),('menu','5806','en-US','IoT Video Channels'),('menu','5806','pt-BR','IoT Video Channels'),('menu','5806','fr-FR','IoT Video Channels'),('menu','5806','ur-PK','IoT Video Channels'),('menu','5806','bn-BD','IoT Video Channels'),
  ('table','ext_iot_video_channel','zh-CN','IoT 视频通道'),('table','ext_iot_video_channel','en-US','IoT Video Channels'),('table','ext_iot_video_channel','pt-BR','IoT Video Channels'),('table','ext_iot_video_channel','fr-FR','IoT Video Channels'),('table','ext_iot_video_channel','ur-PK','IoT Video Channels'),('table','ext_iot_video_channel','bn-BD','IoT Video Channels'),
  ('menu','5807','zh-CN','支付退款'),('menu','5807','en-US','Payment Refunds'),('menu','5807','pt-BR','Payment Refunds'),('menu','5807','fr-FR','Payment Refunds'),('menu','5807','ur-PK','Payment Refunds'),('menu','5807','bn-BD','Payment Refunds'),
  ('table','ext_pay_refund','zh-CN','支付退款'),('table','ext_pay_refund','en-US','Payment Refunds'),('table','ext_pay_refund','pt-BR','Payment Refunds'),('table','ext_pay_refund','fr-FR','Payment Refunds'),('table','ext_pay_refund','ur-PK','Payment Refunds'),('table','ext_pay_refund','bn-BD','Payment Refunds'),
  ('menu','5808','zh-CN','扩展QC抽样计划'),('menu','5808','en-US','EXT QC Sampling Plan'),('menu','5808','pt-BR','EXT QC Sampling Plan'),('menu','5808','fr-FR','EXT QC Sampling Plan'),('menu','5808','ur-PK','EXT QC Sampling Plan'),('menu','5808','bn-BD','EXT QC Sampling Plan'),
  ('table','ext_qc_sampling_plan','zh-CN','扩展QC抽样计划'),('table','ext_qc_sampling_plan','en-US','EXT QC Sampling Plan'),('table','ext_qc_sampling_plan','pt-BR','EXT QC Sampling Plan'),('table','ext_qc_sampling_plan','fr-FR','EXT QC Sampling Plan'),('table','ext_qc_sampling_plan','ur-PK','EXT QC Sampling Plan'),('table','ext_qc_sampling_plan','bn-BD','EXT QC Sampling Plan'),
  ('menu','5809','zh-CN','报表模板'),('menu','5809','en-US','Report Templates'),('menu','5809','pt-BR','Report Templates'),('menu','5809','fr-FR','Report Templates'),('menu','5809','ur-PK','Report Templates'),('menu','5809','bn-BD','Report Templates'),
  ('table','ext_rpt_template','zh-CN','报表模板'),('table','ext_rpt_template','en-US','Report Templates'),('table','ext_rpt_template','pt-BR','Report Templates'),('table','ext_rpt_template','fr-FR','Report Templates'),('table','ext_rpt_template','ur-PK','Report Templates'),('table','ext_rpt_template','bn-BD','Report Templates')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
