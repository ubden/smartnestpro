BEGIN;
-- Bağlantı; ERP'nin anahtarı burada değil, işletim sisteminin kasasındadır.
CREATE TABLE erp(id INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;
-- ERP'deki kaydın bizdeki karşılığı. ours 0: görüldü ama bizde kaydı açılmadı (çizimsiz parça, eşlenmemiş plaka).
-- seen: ERP'nin son söylediği; değişen alan bununla bulunur.
CREATE TABLE external_id(erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, kind TEXT NOT NULL CHECK(kind IN ('customer', 'item', 'order', 'line', 'stock')),
    theirs TEXT NOT NULL, ours INTEGER NOT NULL, seen TEXT NOT NULL, PRIMARY KEY(erp, kind, theirs)) STRICT;
CREATE INDEX external_ours ON external_id(kind, ours);
-- İşlenen iletiler: aynısı ikinci kez işlenmez.
CREATE TABLE inbox(erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, id TEXT NOT NULL, sha TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(erp, id)) STRICT;
CREATE TABLE outbox(id INTEGER PRIMARY KEY, erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, uid TEXT NOT NULL UNIQUE, program INTEGER NOT NULL,
    kind TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('waiting', 'sent', 'failed', 'cancelled', 'dry', 'ready', 'hand')), due INTEGER NOT NULL, json TEXT NOT NULL) STRICT;
CREATE INDEX outbox_state ON outbox(erp, state);
CREATE TABLE erp_log(id INTEGER PRIMARY KEY, erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, at TEXT NOT NULL, bad INTEGER NOT NULL, code TEXT NOT NULL, json TEXT NOT NULL) STRICT;
CREATE INDEX log_erp ON erp_log(erp);
CREATE TABLE material_map(erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, theirs TEXT NOT NULL, json TEXT NOT NULL, PRIMARY KEY(erp, theirs)) STRICT;
-- Kullanıcının görmesi gereken değişiklik; görünce silinir.
CREATE TABLE erp_change(id INTEGER PRIMARY KEY, erp INTEGER NOT NULL REFERENCES erp ON DELETE CASCADE, at TEXT NOT NULL, kind TEXT NOT NULL,
    orders INTEGER, line INTEGER, json TEXT NOT NULL) STRICT;
PRAGMA user_version = 5;
COMMIT;
