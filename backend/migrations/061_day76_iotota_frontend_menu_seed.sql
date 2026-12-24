-- 061: Day 76 / Batch IOT-OTA —— IoT OTA 与视频目录（1 目录 + 9 个真实表页面 + 36 按钮权限 + 六语言词条）。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (5600, 'IoT OTA 与视频', 0, 109, '/iot-ota-video', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'iotota'),
  (5601, 'IoT固件制品', 5600, 1, '/iot-ota-video/firmware-artifact', 'generic/iot_firmware_artifact', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5602, 'IoTOTA指令恢复', 5600, 2, '/iot-ota-video/ota-command-recovery', 'generic/iot_ota_command_recovery', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5603, 'IoTOTA执行', 5600, 3, '/iot-ota-video/ota-execution', 'generic/iot_ota_execution', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5604, 'IoTOTA执行凭证', 5600, 4, '/iot-ota-video/ota-execution-evidence', 'generic/iot_ota_execution_evidence', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5605, 'IoT产品模型草稿', 5600, 5, '/iot-ota-video/product-model-draft', 'generic/iot_product_model_draft', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5606, 'IoT产品模型版本', 5600, 6, '/iot-ota-video/product-model-version', 'generic/iot_product_model_version', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5607, 'IoT视频链接', 5600, 7, '/iot-ota-video/video-link', 'generic/iot_video_link', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5608, 'IoT视频配额', 5600, 8, '/iot-ota-video/video-quota', 'generic/iot_video_quota', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota'),
  (5609, 'IoT视频录像', 5600, 9, '/iot-ota-video/video-recording', 'generic/iot_video_recording', NULL, 1, 0, 'C', '0', '0', 'iotota:table:list', 'system', 103, 1, now(), 'iotota')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (7201, '查询', 5601, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7202, '新增', 5601, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7203, '编辑', 5601, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7204, '删除', 5601, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7205, '查询', 5602, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7206, '新增', 5602, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7207, '编辑', 5602, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7208, '删除', 5602, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7209, '查询', 5603, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7210, '新增', 5603, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7211, '编辑', 5603, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7212, '删除', 5603, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7213, '查询', 5604, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7214, '新增', 5604, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7215, '编辑', 5604, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7216, '删除', 5604, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7217, '查询', 5605, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7218, '新增', 5605, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7219, '编辑', 5605, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7220, '删除', 5605, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7221, '查询', 5606, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7222, '新增', 5606, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7223, '编辑', 5606, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7224, '删除', 5606, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7225, '查询', 5607, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7226, '新增', 5607, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7227, '编辑', 5607, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7228, '删除', 5607, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7229, '查询', 5608, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7230, '新增', 5608, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7231, '编辑', 5608, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7232, '删除', 5608, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button'),
  (7233, '查询', 5609, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:query', '#', 103, 1, now(), 'button'),
  (7234, '新增', 5609, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:add', '#', 103, 1, now(), 'button'),
  (7235, '编辑', 5609, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:edit', '#', 103, 1, now(), 'button'),
  (7236, '删除', 5609, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'iotota:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,5600), (1,5601), (1,5602), (1,5603), (1,5604), (1,5605), (1,5606), (1,5607), (1,5608), (1,5609), (1,7201), (1,7202), (1,7203), (1,7204), (1,7205), (1,7206), (1,7207), (1,7208), (1,7209), (1,7210), (1,7211), (1,7212), (1,7213), (1,7214), (1,7215), (1,7216), (1,7217), (1,7218), (1,7219), (1,7220), (1,7221), (1,7222), (1,7223), (1,7224), (1,7225), (1,7226), (1,7227), (1,7228), (1,7229), (1,7230), (1,7231), (1,7232), (1,7233), (1,7234), (1,7235), (1,7236), (6,5600), (6,5601), (6,5602), (6,5603), (6,5604), (6,5605), (6,5606), (6,5607), (6,5608), (6,5609), (6,7201), (6,7202), (6,7203), (6,7204), (6,7205), (6,7206), (6,7207), (6,7208), (6,7209), (6,7210), (6,7211), (6,7212), (6,7213), (6,7214), (6,7215), (6,7216), (6,7217), (6,7218), (6,7219), (6,7220), (6,7221), (6,7222), (6,7223), (6,7224), (6,7225), (6,7226), (6,7227), (6,7228), (6,7229), (6,7230), (6,7231), (6,7232), (6,7233), (6,7234), (6,7235), (6,7236)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','5600','zh-CN','IoT OTA 与视频'),('menu','5600','en-US','IoT OTA & Video'),('menu','5600','pt-BR','IoT OTA & Video'),('menu','5600','fr-FR','IoT OTA & Video'),('menu','5600','ur-PK','IoT OTA اور ویڈیو'),('menu','5600','bn-BD','IoT OTA & Video'),
  ('menu','5601','zh-CN','IoT固件制品'),('menu','5601','en-US','IoT Firmware Artifacts'),('menu','5601','pt-BR','IoT Firmware Artifacts'),('menu','5601','fr-FR','IoT Firmware Artifacts'),('menu','5601','ur-PK','IoT فرم ویئر نوادرات'),('menu','5601','bn-BD','IoT Firmware Artifacts'),
  ('table','iot_firmware_artifact','zh-CN','IoT固件制品'),('table','iot_firmware_artifact','en-US','IoT Firmware Artifacts'),('table','iot_firmware_artifact','pt-BR','IoT Firmware Artifacts'),('table','iot_firmware_artifact','fr-FR','IoT Firmware Artifacts'),('table','iot_firmware_artifact','ur-PK','IoT فرم ویئر نوادرات'),('table','iot_firmware_artifact','bn-BD','IoT Firmware Artifacts'),
  ('menu','5602','zh-CN','IoTOTA指令恢复'),('menu','5602','en-US','IoT OTA Command Recovery'),('menu','5602','pt-BR','IoT OTA Command Recovery'),('menu','5602','fr-FR','IoT OTA Command Recovery'),('menu','5602','ur-PK','IoT OTA Command Recovery'),('menu','5602','bn-BD','IoT OTA Command Recovery'),
  ('table','iot_ota_command_recovery','zh-CN','IoTOTA指令恢复'),('table','iot_ota_command_recovery','en-US','IoT OTA Command Recovery'),('table','iot_ota_command_recovery','pt-BR','IoT OTA Command Recovery'),('table','iot_ota_command_recovery','fr-FR','IoT OTA Command Recovery'),('table','iot_ota_command_recovery','ur-PK','IoT OTA Command Recovery'),('table','iot_ota_command_recovery','bn-BD','IoT OTA Command Recovery'),
  ('menu','5603','zh-CN','IoTOTA执行'),('menu','5603','en-US','IoT OTA Execution'),('menu','5603','pt-BR','IoT OTA Execution'),('menu','5603','fr-FR','IoT OTA Execution'),('menu','5603','ur-PK','IoT OTA Execution'),('menu','5603','bn-BD','IoT OTA Execution'),
  ('table','iot_ota_execution','zh-CN','IoTOTA执行'),('table','iot_ota_execution','en-US','IoT OTA Execution'),('table','iot_ota_execution','pt-BR','IoT OTA Execution'),('table','iot_ota_execution','fr-FR','IoT OTA Execution'),('table','iot_ota_execution','ur-PK','IoT OTA Execution'),('table','iot_ota_execution','bn-BD','IoT OTA Execution'),
  ('menu','5604','zh-CN','IoTOTA执行凭证'),('menu','5604','en-US','IoT OTA Execution Evidence'),('menu','5604','pt-BR','IoT OTA Execution Evidence'),('menu','5604','fr-FR','IoT OTA Execution Evidence'),('menu','5604','ur-PK','IoT OTA Execution Evidence'),('menu','5604','bn-BD','IoT OTA Execution Evidence'),
  ('table','iot_ota_execution_evidence','zh-CN','IoTOTA执行凭证'),('table','iot_ota_execution_evidence','en-US','IoT OTA Execution Evidence'),('table','iot_ota_execution_evidence','pt-BR','IoT OTA Execution Evidence'),('table','iot_ota_execution_evidence','fr-FR','IoT OTA Execution Evidence'),('table','iot_ota_execution_evidence','ur-PK','IoT OTA Execution Evidence'),('table','iot_ota_execution_evidence','bn-BD','IoT OTA Execution Evidence'),
  ('menu','5605','zh-CN','IoT产品模型草稿'),('menu','5605','en-US','IoT Product Model Draft'),('menu','5605','pt-BR','IoT Product Model Draft'),('menu','5605','fr-FR','IoT Product Model Draft'),('menu','5605','ur-PK','IoT Product Model Draft'),('menu','5605','bn-BD','IoT Product Model Draft'),
  ('table','iot_product_model_draft','zh-CN','IoT产品模型草稿'),('table','iot_product_model_draft','en-US','IoT Product Model Draft'),('table','iot_product_model_draft','pt-BR','IoT Product Model Draft'),('table','iot_product_model_draft','fr-FR','IoT Product Model Draft'),('table','iot_product_model_draft','ur-PK','IoT Product Model Draft'),('table','iot_product_model_draft','bn-BD','IoT Product Model Draft'),
  ('menu','5606','zh-CN','IoT产品模型版本'),('menu','5606','en-US','IoT Product Model Version'),('menu','5606','pt-BR','IoT Product Model Version'),('menu','5606','fr-FR','IoT Product Model Version'),('menu','5606','ur-PK','IoT Product Model Version'),('menu','5606','bn-BD','IoT Product Model Version'),
  ('table','iot_product_model_version','zh-CN','IoT产品模型版本'),('table','iot_product_model_version','en-US','IoT Product Model Version'),('table','iot_product_model_version','pt-BR','IoT Product Model Version'),('table','iot_product_model_version','fr-FR','IoT Product Model Version'),('table','iot_product_model_version','ur-PK','IoT Product Model Version'),('table','iot_product_model_version','bn-BD','IoT Product Model Version'),
  ('menu','5607','zh-CN','IoT视频链接'),('menu','5607','en-US','IoT Video Link'),('menu','5607','pt-BR','IoT Video Link'),('menu','5607','fr-FR','IoT Video Link'),('menu','5607','ur-PK','IoT Video Link'),('menu','5607','bn-BD','IoT Video Link'),
  ('table','iot_video_link','zh-CN','IoT视频链接'),('table','iot_video_link','en-US','IoT Video Link'),('table','iot_video_link','pt-BR','IoT Video Link'),('table','iot_video_link','fr-FR','IoT Video Link'),('table','iot_video_link','ur-PK','IoT Video Link'),('table','iot_video_link','bn-BD','IoT Video Link'),
  ('menu','5608','zh-CN','IoT视频配额'),('menu','5608','en-US','IoT Video Quota'),('menu','5608','pt-BR','IoT Video Quota'),('menu','5608','fr-FR','IoT Video Quota'),('menu','5608','ur-PK','IoT Video Quota'),('menu','5608','bn-BD','IoT Video Quota'),
  ('table','iot_video_quota','zh-CN','IoT视频配额'),('table','iot_video_quota','en-US','IoT Video Quota'),('table','iot_video_quota','pt-BR','IoT Video Quota'),('table','iot_video_quota','fr-FR','IoT Video Quota'),('table','iot_video_quota','ur-PK','IoT Video Quota'),('table','iot_video_quota','bn-BD','IoT Video Quota'),
  ('menu','5609','zh-CN','IoT视频录像'),('menu','5609','en-US','IoT Video Recording'),('menu','5609','pt-BR','IoT Video Recording'),('menu','5609','fr-FR','IoT Video Recording'),('menu','5609','ur-PK','IoT Video Recording'),('menu','5609','bn-BD','IoT Video Recording'),
  ('table','iot_video_recording','zh-CN','IoT视频录像'),('table','iot_video_recording','en-US','IoT Video Recording'),('table','iot_video_recording','pt-BR','IoT Video Recording'),('table','iot_video_recording','fr-FR','IoT Video Recording'),('table','iot_video_recording','ur-PK','IoT Video Recording'),('table','iot_video_recording','bn-BD','IoT Video Recording')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;
