use crate::model::Config;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
pub struct Store {
    path: PathBuf,
}
impl Store {
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let s = Self {
            path: dir.join("routelab.sqlite3"),
        };
        s.conn()?.execute("CREATE TABLE IF NOT EXISTS settings (id INTEGER PRIMARY KEY CHECK(id=1), json TEXT NOT NULL)",[]).map_err(|e|e.to_string())?;
        Ok(s)
    }
    fn conn(&self) -> Result<Connection, String> {
        Connection::open(&self.path).map_err(|e| e.to_string())
    }
    pub fn load(&self) -> Result<Config, String> {
        let c = self.conn()?;
        match c.query_row("SELECT json FROM settings WHERE id=1", [], |r| {
            r.get::<_, String>(0)
        }) {
            Ok(j) => serde_json::from_str(&j).map_err(|e| e.to_string()),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Config::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn save(&self, config: &Config) -> Result<(), String> {
        config.validate()?;
        let j = serde_json::to_string(config).map_err(|e| e.to_string())?;
        self.conn()?.execute("INSERT INTO settings(id,json) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET json=excluded.json",params![j]).map_err(|e|e.to_string())?;
        Ok(())
    }
}
