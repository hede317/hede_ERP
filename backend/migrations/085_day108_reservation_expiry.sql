ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS expire_time timestamptz;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS release_time timestamptz;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS release_reason character varying(32);
CREATE INDEX IF NOT EXISTS idx_wm_stock_reservation_due ON wm_stock_reservation (status, expire_time) WHERE del_flag = '0' AND expire_time IS NOT NULL;
