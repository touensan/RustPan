-- Plan B1: flatten RustPan navigation without changing stable menu or button IDs.
-- The route paths stay identical to the former parent/child paths so bookmarks,
-- active menu matching and management scope detection remain compatible.

UPDATE sys_menu
SET parent_id=0,
    order_num=CASE menu_id
      WHEN 3101 THEN 10 WHEN 5200 THEN 20 WHEN 3110 THEN 30
      WHEN 5610 THEN 40 WHEN 3112 THEN 50 WHEN 3120 THEN 60
      WHEN 5710 THEN 70 WHEN 5730 THEN 80 WHEN 5800 THEN 90
      WHEN 5801 THEN 100 WHEN 5802 THEN 110 ELSE order_num END,
    path=CASE menu_id
      WHEN 3101 THEN 'manage/files' WHEN 5200 THEN 'manage/moderation'
      WHEN 3110 THEN 'manage/accounts' WHEN 5610 THEN 'manage/shares'
      WHEN 3112 THEN 'manage/storage' WHEN 3120 THEN 'manage/traffic'
      WHEN 5710 THEN 'manage/billing' WHEN 5730 THEN 'manage/paid'
      WHEN 5800 THEN 'manage/operations' WHEN 5801 THEN 'manage/users'
      WHEN 5802 THEN 'manage/audit' ELSE path END,
    remark='rustpan:navigation:management',
    update_time=NOW()
WHERE menu_id IN (3101,5200,3110,5610,3112,3120,5710,5730,5800,5801,5802);

UPDATE sys_menu
SET parent_id=0,
    order_num=CASE menu_id
      WHEN 3001 THEN 10 WHEN 3002 THEN 20 WHEN 5600 THEN 30
      WHEN 3020 THEN 40 WHEN 3023 THEN 50 WHEN 3024 THEN 60
      WHEN 5700 THEN 70 WHEN 5720 THEN 80 WHEN 5210 THEN 90
      WHEN 3007 THEN 100 ELSE order_num END,
    path=CASE menu_id
      WHEN 3001 THEN 'pan/files' WHEN 3002 THEN 'pan/recycle'
      WHEN 5600 THEN 'pan/shares' WHEN 3020 THEN 'pan/offline'
      WHEN 3023 THEN 'pan/api' WHEN 3024 THEN 'pan/statistics'
      WHEN 5700 THEN 'pan/billing' WHEN 5720 THEN 'pan/paid'
      WHEN 5210 THEN 'pan/appeals' WHEN 3007 THEN 'pan/account'
      ELSE path END,
    remark='rustpan:navigation:personal',
    update_time=NOW()
WHERE menu_id IN (3001,3002,5600,3020,3023,3024,5700,5720,5210,3007);

-- Keep the old containers as stable authorization records, but remove them from
-- route generation. Existing role-menu rows remain valid and are not broadened.
UPDATE sys_menu
SET status='1', visible='1', remark='rustpan:navigation:retired-container', update_time=NOW()
WHERE menu_id IN (3000,3100);
