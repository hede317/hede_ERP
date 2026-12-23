-- 036: Day 50 夹具收尾 —— 同步 pay_order 主键序列（历史种子/测试显式写入 order_id 后序列停在旧值）。
SELECT setval('pay_order_order_id_seq', GREATEST((SELECT COALESCE(MAX(order_id), 1) FROM pay_order), 1), true);
