-- Day 188：Modbus TCP 真实设备采集配置与点位表。
CREATE TABLE IF NOT EXISTS iot_modbus_device (
    tenant_id varchar(20) NOT NULL DEFAULT '000000',
    device_id bigint NOT NULL,
    host varchar(255) NOT NULL,
    port integer NOT NULL DEFAULT 502,
    unit_id integer NOT NULL DEFAULT 1,
    timeout_ms integer NOT NULL DEFAULT 2000,
    enabled smallint NOT NULL DEFAULT 1,
    create_time timestamptz DEFAULT now(),
    update_time timestamptz DEFAULT now(),
    PRIMARY KEY (tenant_id, device_id)
);

CREATE TABLE IF NOT EXISTS iot_modbus_point (
    point_id bigint NOT NULL,
    tenant_id varchar(20) NOT NULL DEFAULT '000000',
    device_id bigint NOT NULL,
    property_code varchar(64) NOT NULL,
    property_name varchar(128) DEFAULT NULL,
    function_code smallint NOT NULL DEFAULT 3,
    address integer NOT NULL DEFAULT 0,
    quantity integer NOT NULL DEFAULT 1,
    data_type varchar(16) NOT NULL DEFAULT 'U16',
    scale numeric(18,6) NOT NULL DEFAULT 1,
    value_offset numeric(18,6) NOT NULL DEFAULT 0,
    byte_order varchar(8) NOT NULL DEFAULT 'ABCD',
    unit varchar(32) DEFAULT NULL,
    enabled smallint NOT NULL DEFAULT 1,
    create_time timestamptz DEFAULT now(),
    update_time timestamptz DEFAULT now(),
    PRIMARY KEY (tenant_id, point_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_iot_modbus_point_property ON iot_modbus_point (tenant_id, device_id, property_code);
CREATE INDEX IF NOT EXISTS idx_iot_modbus_point_device ON iot_modbus_point (tenant_id, device_id, point_id);