use rusqlite::{params, Connection};

use crate::hotkey::Hotkey;
use crate::models::{Shortcut, Software};

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open() -> rusqlite::Result<Db> {
        let path = crate::settings::exe_dir().join("hotkeys.db");
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_memory() -> rusqlite::Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Db> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS software (
                id    INTEGER PRIMARY KEY AUTOINCREMENT,
                name  TEXT NOT NULL,
                exe   TEXT NOT NULL DEFAULT '',
                alias TEXT NOT NULL DEFAULT '',
                path  TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS shortcut (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                software_id INTEGER NOT NULL REFERENCES software(id) ON DELETE CASCADE,
                action      TEXT NOT NULL,
                mods        INTEGER NOT NULL DEFAULT 0,
                key         TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                category    TEXT NOT NULL DEFAULT '',
                tags        TEXT NOT NULL DEFAULT '',
                source      TEXT NOT NULL DEFAULT '手動登録',
                use_count   INTEGER NOT NULL DEFAULT 0,
                note        TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_shortcut_software ON shortcut(software_id);",
        )?;
        Ok(Db { conn })
    }

    pub fn load_software(&self) -> rusqlite::Result<Vec<Software>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, exe, alias, path FROM software")?;
        let rows = stmt.query_map([], |r| {
            Ok(Software {
                id: r.get(0)?,
                name: r.get(1)?,
                exe: r.get(2)?,
                alias: r.get(3)?,
                path: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn load_shortcuts(&self) -> rusqlite::Result<Vec<Shortcut>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, software_id, action, mods, key, description, category, tags, source, use_count, note
             FROM shortcut",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Shortcut {
                id: r.get(0)?,
                software_id: r.get(1)?,
                action: r.get(2)?,
                hotkey: Hotkey {
                    mods: r.get::<_, i64>(3)? as u8,
                    key: r.get(4)?,
                },
                description: r.get(5)?,
                category: r.get(6)?,
                tags: r.get(7)?,
                source: r.get(8)?,
                use_count: r.get(9)?,
                note: r.get(10)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_software(&self, name: &str, exe: &str, path: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO software (name, exe, path) VALUES (?1, ?2, ?3)",
            params![name, exe, path],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn insert_shortcut(&self, s: &Shortcut) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO shortcut (software_id, action, mods, key, description, category, tags, source, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                s.software_id,
                s.action,
                s.hotkey.mods as i64,
                s.hotkey.key,
                s.description,
                s.category,
                s.tags,
                s.source,
                s.note
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// source と use_count は編集で変更しない
    pub fn update_shortcut(&self, s: &Shortcut) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE shortcut SET software_id=?1, action=?2, mods=?3, key=?4,
             description=?5, category=?6, tags=?7, note=?8 WHERE id=?9",
            params![
                s.software_id,
                s.action,
                s.hotkey.mods as i64,
                s.hotkey.key,
                s.description,
                s.category,
                s.tags,
                s.note,
                s.id
            ],
        )?;
        Ok(())
    }

    pub fn delete_shortcut(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM shortcut WHERE id=?1", params![id])?;
        Ok(())
    }

    /// ソフトを削除する（ショートカットは ON DELETE CASCADE で一括削除）
    pub fn delete_software(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM software WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn bump_use_count(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE shortcut SET use_count = use_count + 1 WHERE id=?1",
            params![id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(software_id: i64) -> Shortcut {
        Shortcut {
            software_id,
            action: "コマンドパレット".to_string(),
            hotkey: Hotkey::parse("Ctrl+Shift+P"),
            description: "コマンド一覧を開く".to_string(),
            category: "基本".to_string(),
            tags: "頻用, パレット".to_string(),
            source: "手動登録".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn crud_roundtrip() {
        let db = Db::open_memory().unwrap();
        let sw = db.insert_software("VS Code", "code.exe", "").unwrap();
        let id = db.insert_shortcut(&sample(sw)).unwrap();

        let loaded = db.load_shortcuts().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].hotkey.text(), "Ctrl+Shift+P");
        assert_eq!(loaded[0].action, "コマンドパレット");

        let mut s = loaded[0].clone();
        s.action = "Quick Open".to_string();
        s.hotkey = Hotkey::parse("Ctrl+P");
        db.update_shortcut(&s).unwrap();
        db.bump_use_count(id).unwrap();

        let loaded = db.load_shortcuts().unwrap();
        assert_eq!(loaded[0].hotkey.text(), "Ctrl+P");
        assert_eq!(loaded[0].use_count, 1);

        db.delete_shortcut(id).unwrap();
        assert!(db.load_shortcuts().unwrap().is_empty());
        // ソフト側は残る
        assert_eq!(db.load_software().unwrap().len(), 1);
    }

    #[test]
    fn cascade_delete_via_software() {
        let db = Db::open_memory().unwrap();
        let sw = db.insert_software("Excel", "excel.exe", "").unwrap();
        db.insert_shortcut(&sample(sw)).unwrap();
        db.delete_software(sw).unwrap();
        assert!(db.load_shortcuts().unwrap().is_empty());
        assert!(db.load_software().unwrap().is_empty());
    }
}
