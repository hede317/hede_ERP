-- 077: Day 92 —— 仓储预留释放时间字段（销售订单取消/关闭释放预留时写入）。
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS release_time timestamp with time zone;
