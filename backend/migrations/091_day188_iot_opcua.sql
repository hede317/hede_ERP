-- Day 188：OPC-UA 真实设备采集配置与节点表。
CREATE TABLE IF NOT EXISTS iot_opcua_device (
    tenant_id varchar(20) NOT NULL DEFAULT '000000',
    device_id bigint NOT NULL,
    endpoint_url varchar(512) NOT NULL,
    security_policy varchar(64) NOT NULL DEFAULT 'None',
    security_mode varchar(32) NOT NULL DEFAULT 'None',
    username varchar(128) DEFAULT NULL,
    password varchar(256) DEFAULT NULL,
    timeout_ms integer NOT NULL DEFAULT 5000,
    enabled smallint NOT NULL DEFAULT 1,
    create_time timestamptz DEFAULT now(),
    update_time timestamptz DEFAULT now(),
    PRIMARY KEY (tenant_id, device_id)
);

CREATE TABLE IF NOT EXISTS iot_opcua_point (
    point_id bigint NOT NULL,
    tenant_id varchar(20) NOT NULL DEFAULT '000000',
    device_id bigint NOT NULL,
    property_code varchar(64) NOT NULL,
    property_name varchar(128) DEFAULT NULL,
    node_id varchar(512) NOT NULL,
    data_type varchar(16) NOT NULL DEFAULT 'AUTO',
    scale numeric(18,6) NOT NULL DEFAULT 1,
    value_offset numeric(18,6) NOT NULL DEFAULT 0,
    unit varchar(32) DEFAULT NULL,
    enabled smallint NOT NULL DEFAULT 1,
    create_time timestamptz DEFAULT now(),
    update_time timestamptz DEFAULT now(),
    PRIMARY KEY (tenant_id, point_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_iot_opcua_point_property ON iot_opcua_point (tenant_id, device_id, property_code);
CREATE INDEX IF NOT EXISTS idx_iot_opcua_point_device ON iot_opcua_point (tenant_id, device_id, point_id);