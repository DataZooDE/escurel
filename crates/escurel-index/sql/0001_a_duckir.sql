-- Stage 1 (vector): install + load `duckir` from community when
-- `ESCUREL_INDEX_VECTOR` enables DuckIR vector indexes (the default).
-- Skipped when `ESCUREL_INDEX_VECTOR=none` so air-gapped bare-metal boots
-- never attempt a community extension download or load `duckir`.
INSTALL duckir FROM community;
LOAD duckir;
