-- Keep the upstream authorization records, but remove starter-only screens from
-- RustPan navigation. Permissions continue to work for dedicated business pages.
UPDATE sys_menu
SET visible='1', update_time=NOW(), remark='rustpan:navigation:hidden-starter'
WHERE menu_id IN (100,103,104,105,106);

UPDATE sys_menu
SET menu_name='用户管理', icon='user', update_time=NOW()
WHERE menu_id=5801;
