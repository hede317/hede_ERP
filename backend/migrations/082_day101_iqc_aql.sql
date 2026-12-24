-- Day 101：IQC 检验与 AQL 抽样联动——记录创建时匹配的抽样方案与判定阈值
ALTER TABLE qc_iqc ADD COLUMN IF NOT EXISTS sampling_plan_id bigint;
ALTER TABLE qc_iqc ADD COLUMN IF NOT EXISTS sampling_plan_code varchar(64);
ALTER TABLE qc_iqc ADD COLUMN IF NOT EXISTS aql varchar(32);
ALTER TABLE qc_iqc ADD COLUMN IF NOT EXISTS accept_qty numeric;
ALTER TABLE qc_iqc ADD COLUMN IF NOT EXISTS reject_qty numeric;
