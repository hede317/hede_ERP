-- Day 94：库存预留按批次/效期 FIFO 优先，预留记录落批次与效期
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS batch_id BIGINT;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS batch_code VARCHAR(64);
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS expire_date TIMESTAMPTZ;