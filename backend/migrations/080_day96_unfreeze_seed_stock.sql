-- Day 96：修复历史种子/示例库存 frozen_flag 默认 1（被 wm_stockx 判为 FROZEN）导致可用量为 0 的问题，
-- 仅对本次修复前（2026-12-24 00:00 +08 之前）创建且数量 > 0 的库存行解冻；之后按业务冻结语义写入的不受影响。
UPDATE wm_material_stock SET frozen_flag = 0, update_time = now()
WHERE frozen_flag = 1
  AND COALESCE(stock_quantity, 0) > 0
  AND create_time < TIMESTAMPTZ '2026-12-24T00:00:00+08';
