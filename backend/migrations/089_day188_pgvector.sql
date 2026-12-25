-- Day 188：pgvector 向量存储与检索。
-- 本机/生产 PostgreSQL 安装 pgvector 后自动启用：
--   ext_ai_chunk.embedding_vec       任意维度向量（配合 embedding_dim 过滤）
--   ext_ai_chunk.embedding_vec_1536  固定 1536 维向量（text-embedding-3-small 等主流模型，建 HNSW 余弦索引）
-- 未安装 pgvector 或应用账号无权限时迁移不阻塞，代码自动回退 JSON 向量 + 内存余弦。
DO $$
BEGIN
    BEGIN
        CREATE EXTENSION IF NOT EXISTS vector;
    EXCEPTION WHEN OTHERS THEN
        RAISE NOTICE 'pgvector extension unavailable, fallback to JSON embeddings: %', SQLERRM;
    END;

    IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector') THEN
        BEGIN
            EXECUTE 'ALTER TABLE ext_ai_chunk ADD COLUMN IF NOT EXISTS embedding_vec vector';
            EXECUTE 'ALTER TABLE ext_ai_chunk ADD COLUMN IF NOT EXISTS embedding_vec_1536 vector(1536)';
            EXECUTE 'ALTER TABLE ext_ai_chunk ADD COLUMN IF NOT EXISTS embedding_dim integer';
            EXECUTE 'CREATE INDEX IF NOT EXISTS idx_ext_ai_chunk_embedding_dim ON ext_ai_chunk (tenant_id, embedding_dim)';
        EXCEPTION WHEN OTHERS THEN
            RAISE NOTICE 'pgvector columns/index creation skipped: %', SQLERRM;
        END;

        BEGIN
            EXECUTE 'CREATE INDEX IF NOT EXISTS idx_ext_ai_chunk_embedding_vec_1536_hnsw ON ext_ai_chunk USING hnsw (embedding_vec_1536 vector_cosine_ops)';
        EXCEPTION WHEN OTHERS THEN
            RAISE NOTICE 'pgvector HNSW index skipped: %', SQLERRM;
        END;
    END IF;
END $$;