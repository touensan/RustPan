-- Upgrade an existing framework database to the RustPan member baseline.
-- Fresh init runs migrations before seed.json; the bundled seed therefore
-- contains this same restricted common role. Do not change 0001/0002 checksums.
-- Only common grants are reset. Account IDs, explicit user-role assignments,
-- administrator roles and other roles' grants remain unchanged.
DELETE FROM sys_role_menu
WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key = 'common');

DELETE FROM sys_role_dept
WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key = 'common');

UPDATE sys_role
SET role_name = '普通网盘用户',
    data_scope = '5',
    remark = '仅本人网盘功能；系统管理权限须单独授权'
WHERE role_key = 'common';
