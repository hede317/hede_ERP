ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS consumed_quantity numeric(18,6) DEFAULT 0;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS consumed_time timestamptz;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS consumed_by_doc_type character varying(32);
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS consumed_by_doc_id bigint;
ALTER TABLE wm_stock_reservation ADD COLUMN IF NOT EXISTS consumed_by_doc_no character varying(64);
