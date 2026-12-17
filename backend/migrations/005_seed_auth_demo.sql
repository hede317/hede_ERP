-- 005: 登录认证 POC 的演示租户与管理员账号。
-- 密码为 admin123 的 BCrypt 哈希，来自原项目默认种子数据；生产环境必须替换并强制改密。

INSERT INTO sys_tenant (id, tenant_id, contact_user_name, company_name, status, del_flag, create_time)
VALUES (1, '000000', '管理员', 'hede_ERP 演示租户', '0', '0', now())
ON CONFLICT DO NOTHING;

INSERT INTO sys_user (user_id, tenant_id, user_name, nick_name, user_type, email, phonenumber, password, status, del_flag, create_time)
VALUES (1, '000000', 'admin', '系统管理员', 'sys_user', 'admin@hede_ERP.local', '15888888888',
        '$2a$10$7JB720yubVSZvUI0rEqK/.VqGOZTH.ulu33dHOiBE8ByOhJIrdAu2', '0', '0', now())
ON CONFLICT DO NOTHING;
