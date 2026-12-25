-- Day 188：新增 IoT 采集配置表（Modbus / OPC-UA）六语言元数据词条。
-- 幂等 upsert，供 /api/v1/meta/tables 与元数据驱动表格显示。
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'zh-CN', '物联网 Modbus 设备') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'en-US', 'IoT Modbus Device') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'pt-BR', 'Dispositivo Modbus IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'fr-FR', 'Appareil Modbus IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'ur-PK', 'IoT Modbus ڈیوائس') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_device', 'bn-BD', 'IoT Modbus ডিভাইস') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'zh-CN', '物联网 Modbus 点位') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'en-US', 'IoT Modbus Point') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'pt-BR', 'Ponto Modbus IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'fr-FR', 'Point Modbus IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'ur-PK', 'IoT Modbus پوائنٹ') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_modbus_point', 'bn-BD', 'IoT Modbus পয়েন্ট') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'zh-CN', '物联网 OPC-UA 设备') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'en-US', 'IoT OPC-UA Device') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'pt-BR', 'Dispositivo OPC-UA IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'fr-FR', 'Appareil OPC-UA IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'ur-PK', 'IoT OPC-UA ڈیوائس') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_device', 'bn-BD', 'IoT OPC-UA ডিভাইস') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'zh-CN', '物联网 OPC-UA 点位') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'en-US', 'IoT OPC-UA Point') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'pt-BR', 'Ponto OPC-UA IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'fr-FR', 'Point OPC-UA IoT') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'ur-PK', 'IoT OPC-UA پوائنٹ') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('table', 'iot_opcua_point', 'bn-BD', 'IoT OPC-UA পয়েন্ট') ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text;
