use serde::{Deserialize, Serialize};
use rusqlite::Connection;
use tauri::{AppHandle, Manager, Emitter};
use tauri_plugin_sql::{Migration, MigrationKind};
use std::net::TcpStream;
use std::path::Path as FsPath;
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::io::Read;
use ssh2::Session;

mod path_util;
mod osc7; // tests unitarios del parser; sync de producto fuera de alcance
pub mod preferences;
pub mod snippets;
pub mod theme_wallpapers;
pub mod edit_util;
pub mod edit_session;
pub mod fake_sftp;
pub mod elevated_upload;
pub mod notes;
pub mod ssh_negotiation;
pub mod upload_scan;
pub mod p2p_transfer;
pub mod pty_write_policy;
pub mod pty_writer;
pub mod ai;
mod external_edit;

use path_util::{join_remote_path, shell_quote};
use edit_session::SharedEditSessions;
use edit_util::ActiveTransferRegistry;
use external_edit::{
    confirm_edit_upload, disconnect_edit_sessions_for_terminal, dismiss_edit_change,
    edit_session_upload_with_sudo, get_preferred_external_editor_cmd, manage_edit_state,
    probe_external_edit, set_preferred_external_editor_cmd, sftp_cancel_transfer,
    sftp_copy_between_sessions, sftp_download_file, sftp_download_file_with_progress,
    sftp_ensure_remote_dir, sftp_pick_download_path, sftp_read_remote_history_paged,
    sftp_upload_file, start_external_edit, stop_external_edit, sweep_orphans_on_startup,
    EditWatchers,
};
use preferences::ensure_app_preferences_schema;
use theme_wallpapers::ThemeWallpaperDto;

// --- State: UNA Session SSH por terminal (PTY + SFTP como canales) ---
/// Session compartida: channel PTY + sftp() como canal aparte.
/// Nunca llamar set_blocking(true) aquí: corrompe el PTY no bloqueante.
pub struct LiveSsh {
    pub session: Session,
    pub channel: ssh2::Channel,
}

/// `.0`: Sessions vivas por `terminal_id`. `.1`: escritores PTY serializados por sesión.
pub struct SshConnections(
    pub Arc<Mutex<HashMap<String, Arc<Mutex<LiveSsh>>>>>,
    pub pty_writer::PtyWriterRegistry,
);

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SftpDirEntry {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
}

// --- Models ---
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ConnectionFolder {
    id: Option<i64>,
    name: String,
    sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionProfile {
    id: Option<i64>,
    folder_id: Option<i64>,
    name: String,
    host: String,
    port: u16,
    username: String,
    auth_type: String, // "password" or "key"
    password: Option<String>,
    /// Contenido PEM/texto de la llave privada (no ruta de archivo).
    private_key: Option<String>,
    passphrase: Option<String>,
    keepalive: u32,
    tunnel_type: String, // "none", "local", "dynamic"
    tunnel_local_port: Option<u16>,
    tunnel_dest: Option<String>,
}

#[derive(Clone, Serialize)]
pub(crate) struct SshStdoutPayload {
    pub(crate) terminal_id: String,
    pub(crate) data: String,
}

#[derive(Clone, Serialize)]
struct SshClosedPayload {
    terminal_id: String,
    error: Option<String>,
}

// --- Helpers ---
fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute("PRAGMA foreign_keys = ON;", [])
        .map_err(|e| e.to_string())?;
    conn.execute_batch(include_str!("../migrations/001_initial_schema.sql"))
        .map_err(|e| format!("Error al inicializar base de datos: {}", e))?;
    ensure_auth_private_key_column(conn)?;
    ensure_connection_folders_schema(conn)?;
    ensure_app_preferences_schema(conn)?;
    snippets::ensure_snippets_schema(conn)?;
    theme_wallpapers::ensure_theme_wallpapers_schema(conn)?;
    notes::ensure_notes_schema(conn)?;
    Ok(())
}

fn app_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("No se pudo resolver app_data_dir: {}", e))
}

#[tauri::command]
fn get_notes_cmd(app: AppHandle) -> Result<Vec<notes::NoteDto>, String> {
    let conn = get_db_conn(&app)?;
    notes::get_notes(&conn)
}

#[tauri::command]
fn create_note_cmd(app: AppHandle, title: String, content: String) -> Result<notes::NoteDto, String> {
    let conn = get_db_conn(&app)?;
    notes::create_note(&conn, &title, &content)
}

#[tauri::command]
fn update_note_cmd(app: AppHandle, id: i64, title: String, content: String) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    notes::update_note(&conn, id, &title, &content)
}

#[tauri::command]
fn delete_note_cmd(app: AppHandle, id: i64) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    notes::delete_note(&conn, id)
}

#[tauri::command]
fn get_theme_wallpaper_cmd(app: AppHandle, theme_id: String) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::get_theme_wallpaper(&conn, &data, &theme_id)
}

#[tauri::command]
fn set_theme_wallpaper_file_cmd(
    app: AppHandle,
    theme_id: String,
    source_path: String,
    label: String,
    opacity: f64,
) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::set_theme_wallpaper_file(&conn, &data, &theme_id, &source_path, &label, opacity)
}

#[tauri::command]
fn set_theme_wallpaper_bytes_cmd(
    app: AppHandle,
    theme_id: String,
    bytes: Vec<u8>,
    ext: String,
    label: String,
    opacity: f64,
) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::set_theme_wallpaper_bytes(&conn, &data, &theme_id, &bytes, &ext, &label, opacity)
}

#[tauri::command]
fn set_theme_wallpaper_data_url_cmd(
    app: AppHandle,
    theme_id: String,
    data_url: String,
    label: String,
    opacity: f64,
) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::set_theme_wallpaper_data_url(&conn, &data, &theme_id, &data_url, &label, opacity)
}

#[tauri::command]
fn set_theme_wallpaper_url_cmd(
    app: AppHandle,
    theme_id: String,
    url: String,
    label: String,
    opacity: f64,
) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::set_theme_wallpaper_url(&conn, &data, &theme_id, &url, &label, opacity)
}

#[tauri::command]
fn set_theme_wallpaper_opacity_cmd(
    app: AppHandle,
    theme_id: String,
    opacity: f64,
) -> Result<ThemeWallpaperDto, String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::set_theme_wallpaper_opacity(&conn, &data, &theme_id, opacity)
}

#[tauri::command]
fn clear_theme_wallpaper_cmd(app: AppHandle, theme_id: String) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    let data = app_data_dir(&app)?;
    theme_wallpapers::clear_theme_wallpaper(&conn, &data, &theme_id)
}

/// Idempotent: renombra `key_path` → `private_key` en DBs existentes / tests con 001.
fn ensure_auth_private_key_column(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(auth_credentials)")
        .map_err(|e| e.to_string())?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?;
    let mut has_key_path = false;
    let mut has_private_key = false;
    for col in cols {
        let name = col.map_err(|e| e.to_string())?;
        if name == "key_path" {
            has_key_path = true;
        }
        if name == "private_key" {
            has_private_key = true;
        }
    }

    if has_key_path && !has_private_key {
        conn.execute(
            "ALTER TABLE auth_credentials RENAME COLUMN key_path TO private_key",
            [],
        )
        .map_err(|e| format!("Error al renombrar key_path a private_key: {}", e))?;
    } else if !has_private_key {
        conn.execute(
            "ALTER TABLE auth_credentials ADD COLUMN private_key TEXT",
            [],
        )
        .map_err(|e| format!("Error al añadir private_key: {}", e))?;
    }

    Ok(())
}

/// Idempotent folders schema for rusqlite path + in-memory tests (plugin migration 002 runs once).
fn ensure_connection_folders_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS connection_folders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_connection_folders_sort ON connection_folders(sort_order);
        INSERT INTO connection_folders (name, sort_order)
        SELECT 'General', 0
        WHERE NOT EXISTS (SELECT 1 FROM connection_folders WHERE name = 'General');
        "#,
    )
    .map_err(|e| format!("Error al crear connection_folders: {}", e))?;

    let has_folder_id = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(profiles)")
            .map_err(|e| e.to_string())?;
        let cols = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| e.to_string())?;
        let mut found = false;
        for col in cols {
            if col.map_err(|e| e.to_string())? == "folder_id" {
                found = true;
                break;
            }
        }
        found
    };

    if !has_folder_id {
        conn.execute(
            "ALTER TABLE profiles ADD COLUMN folder_id INTEGER REFERENCES connection_folders(id) ON DELETE CASCADE",
            [],
        )
        .map_err(|e| format!("Error al añadir folder_id: {}", e))?;
    }

    conn.execute(
        "UPDATE profiles SET folder_id = (SELECT id FROM connection_folders WHERE name = 'General' LIMIT 1) WHERE folder_id IS NULL",
        [],
    )
    .map_err(|e| format!("Error al backfill folder_id: {}", e))?;

    Ok(())
}

fn default_folder_id(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT id FROM connection_folders WHERE name = 'General' ORDER BY id LIMIT 1",
        [],
        |row| row.get(0),
    )
    .map_err(|e| format!("Carpeta General no encontrada: {}", e))
}

pub(crate) fn get_db_conn(app: &AppHandle) -> Result<Connection, String> {
    migrate_legacy_bundle_data(app)?;
    let app_config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&app_config_dir).map_err(|e| e.to_string())?;
    let db_path = app_config_dir.join("nekossh.db");
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    init_schema(&conn)?;
    Ok(conn)
}

/// Bundle id legacy (`com.roberto.app`) → `com.nekossh.app`.
/// Copia `nekossh.db` (+ wal/shm) y `edit-sessions` si el destino aún no existe.
fn migrate_legacy_bundle_data(app: &AppHandle) -> Result<(), String> {
    const LEGACY_ID: &str = "com.roberto.app";

    let new_config = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let Some(roaming_parent) = new_config.parent() else {
        return Ok(());
    };
    let legacy_config = roaming_parent.join(LEGACY_ID);
    if !legacy_config.exists() {
        return Ok(());
    }

    std::fs::create_dir_all(&new_config).map_err(|e| e.to_string())?;

    let new_db = new_config.join("nekossh.db");
    if !new_db.exists() {
        let legacy_db = legacy_config.join("nekossh.db");
        if legacy_db.exists() {
            std::fs::copy(&legacy_db, &new_db).map_err(|e| {
                format!(
                    "Error al migrar BD de {} a {}: {}",
                    legacy_db.display(),
                    new_db.display(),
                    e
                )
            })?;
            for suffix in ["-wal", "-shm"] {
                let src = legacy_config.join(format!("nekossh.db{suffix}"));
                if src.exists() {
                    let dst = new_config.join(format!("nekossh.db{suffix}"));
                    let _ = std::fs::copy(&src, &dst);
                }
            }
        }
    }

    // Temps de edición externa viven en app_data_dir (misma carpeta Roaming en Windows).
    if let Ok(new_data) = app.path().app_data_dir() {
        let legacy_data = roaming_parent.join(LEGACY_ID);
        let legacy_sessions = legacy_data.join("edit-sessions");
        let new_sessions = new_data.join("edit-sessions");
        if legacy_sessions.is_dir() && !new_sessions.exists() {
            let _ = std::fs::create_dir_all(&new_data);
            let _ = copy_dir_recursive(&legacy_sessions, &new_sessions);
        }
    }

    Ok(())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn list_folders_from_db(conn: &Connection) -> Result<Vec<ConnectionFolder>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, sort_order FROM connection_folders ORDER BY sort_order ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(ConnectionFolder {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut folders = Vec::new();
    for row in rows {
        folders.push(row.map_err(|e| e.to_string())?);
    }
    Ok(folders)
}

fn create_folder_in_db(conn: &Connection, name: &str, sort_order: i32) -> Result<i64, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("El nombre de carpeta no puede estar vacío".to_string());
    }
    conn.execute(
        "INSERT INTO connection_folders (name, sort_order) VALUES (?1, ?2)",
        (trimmed, sort_order),
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn update_folder_in_db(conn: &Connection, id: i64, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("El nombre de carpeta no puede estar vacío".to_string());
    }
    let updated = conn
        .execute(
            "UPDATE connection_folders SET name = ?1 WHERE id = ?2",
            (trimmed, id),
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        return Err(format!("Carpeta {} no encontrada", id));
    }
    Ok(())
}

fn delete_folder_in_db(conn: &Connection, id: i64) -> Result<(), String> {
    // Explicit cascade: profiles (and their credentials/tunnels via profile FKs).
    conn.execute("DELETE FROM profiles WHERE folder_id = ?1", [id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM connection_folders WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn count_profiles_in_folder(conn: &Connection, folder_id: i64) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM profiles WHERE folder_id = ?1",
        [folder_id],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

fn list_profiles_from_db(conn: &Connection) -> Result<Vec<ConnectionProfile>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.folder_id, p.name, p.host, p.port, p.username, p.keepalive, 
                    c.auth_type, c.password, c.private_key, c.passphrase,
                    t.tunnel_type, t.local_port, t.dest
             FROM profiles p
             LEFT JOIN auth_credentials c ON p.id = c.profile_id
             LEFT JOIN ssh_tunnels t ON p.id = t.profile_id
             ORDER BY p.folder_id ASC, p.name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(ConnectionProfile {
                id: row.get(0)?,
                folder_id: row.get(1)?,
                name: row.get(2)?,
                host: row.get(3)?,
                port: row.get(4)?,
                username: row.get(5)?,
                keepalive: row.get(6)?,
                auth_type: row.get(7).unwrap_or_else(|_| "password".to_string()),
                password: row.get(8)?,
                private_key: row.get(9)?,
                passphrase: row.get(10)?,
                tunnel_type: row.get(11).unwrap_or_else(|_| "none".to_string()),
                tunnel_local_port: row.get(12)?,
                tunnel_dest: row.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut profiles = Vec::new();
    for row in rows {
        profiles.push(row.map_err(|e| e.to_string())?);
    }
    Ok(profiles)
}

fn resolve_folder_id(conn: &Connection, folder_id: Option<i64>) -> Result<i64, String> {
    match folder_id {
        Some(id) => {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM connection_folders WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                return Err(format!("Carpeta {} no existe", id));
            }
            Ok(id)
        }
        None => default_folder_id(conn),
    }
}

fn create_profile_in_db(conn: &mut Connection, profile: &ConnectionProfile) -> Result<i64, String> {
    let folder_id = resolve_folder_id(conn, profile.folder_id)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO profiles (name, host, port, username, keepalive, folder_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (
            &profile.name,
            &profile.host,
            profile.port,
            &profile.username,
            profile.keepalive,
            folder_id,
        ),
    )
    .map_err(|e| e.to_string())?;

    let profile_id = tx.last_insert_rowid();

    tx.execute(
        "INSERT INTO auth_credentials (profile_id, auth_type, password, private_key, passphrase) 
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            profile_id,
            &profile.auth_type,
            &profile.password,
            &profile.private_key,
            &profile.passphrase,
        ),
    )
    .map_err(|e| e.to_string())?;

    if profile.tunnel_type != "none" {
        tx.execute(
            "INSERT INTO ssh_tunnels (profile_id, tunnel_type, local_port, dest) 
             VALUES (?1, ?2, ?3, ?4)",
            (
                profile_id,
                &profile.tunnel_type,
                profile.tunnel_local_port,
                &profile.tunnel_dest,
            ),
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(profile_id)
}

fn update_profile_in_db(conn: &mut Connection, profile: &ConnectionProfile) -> Result<(), String> {
    let profile_id = profile
        .id
        .ok_or_else(|| "Missing profile ID for update".to_string())?;
    let folder_id = resolve_folder_id(conn, profile.folder_id)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "UPDATE profiles SET name = ?1, host = ?2, port = ?3, username = ?4, keepalive = ?5, folder_id = ?6 WHERE id = ?7",
        (
            &profile.name,
            &profile.host,
            profile.port,
            &profile.username,
            profile.keepalive,
            folder_id,
            profile_id,
        ),
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT OR REPLACE INTO auth_credentials (profile_id, auth_type, password, private_key, passphrase) 
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            profile_id,
            &profile.auth_type,
            &profile.password,
            &profile.private_key,
            &profile.passphrase,
        ),
    )
    .map_err(|e| e.to_string())?;

    tx.execute("DELETE FROM ssh_tunnels WHERE profile_id = ?1", [profile_id])
        .map_err(|e| e.to_string())?;

    if profile.tunnel_type != "none" {
        tx.execute(
            "INSERT INTO ssh_tunnels (profile_id, tunnel_type, local_port, dest) 
             VALUES (?1, ?2, ?3, ?4)",
            (
                profile_id,
                &profile.tunnel_type,
                profile.tunnel_local_port,
                &profile.tunnel_dest,
            ),
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn delete_profile_in_db(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM profiles WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// --- Commands ---
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
async fn list_folders(app: AppHandle) -> Result<Vec<ConnectionFolder>, String> {
    let conn = get_db_conn(&app)?;
    list_folders_from_db(&conn)
}

#[tauri::command]
async fn create_folder(app: AppHandle, name: String, sort_order: Option<i32>) -> Result<i64, String> {
    let conn = get_db_conn(&app)?;
    create_folder_in_db(&conn, &name, sort_order.unwrap_or(0))
}

#[tauri::command]
async fn update_folder(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    update_folder_in_db(&conn, id, &name)
}

#[tauri::command]
async fn delete_folder(app: AppHandle, id: i64) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    delete_folder_in_db(&conn, id)
}

#[tauri::command]
async fn get_folder_connection_count(app: AppHandle, id: i64) -> Result<i64, String> {
    let conn = get_db_conn(&app)?;
    count_profiles_in_folder(&conn, id)
}

#[tauri::command]
async fn get_profiles(app: AppHandle) -> Result<Vec<ConnectionProfile>, String> {
    let conn = get_db_conn(&app)?;
    list_profiles_from_db(&conn)
}

#[tauri::command]
async fn create_profile(app: AppHandle, profile: ConnectionProfile) -> Result<i64, String> {
    let mut conn = get_db_conn(&app)?;
    create_profile_in_db(&mut conn, &profile)
}

#[tauri::command]
async fn update_profile(app: AppHandle, profile: ConnectionProfile) -> Result<(), String> {
    let mut conn = get_db_conn(&app)?;
    update_profile_in_db(&mut conn, &profile)
}

#[tauri::command]
async fn delete_profile(app: AppHandle, id: i64) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    delete_profile_in_db(&conn, id)
}

// --- SSH / SFTP helpers ---
fn authenticate_session(
    host: &str,
    port: u16,
    username: &str,
    auth_type: &str,
    password: Option<&str>,
    private_key: Option<&str>,
    passphrase: Option<&str>,
    keepalive_secs: u32,
) -> Result<Session, String> {
    // Reintentos: en Windows/WinCNG (y bajo MaxStartups) el KEX a veces falla con Session(-8).
    let mut last_err = String::from("Error de handshake SSH desconocido");
    for attempt in 1..=3 {
        match authenticate_session_once(
            host,
            port,
            username,
            auth_type,
            password,
            private_key,
            passphrase,
            keepalive_secs,
        ) {
            Ok(sess) => return Ok(sess),
            Err(e) => {
                last_err = e.clone();
                let kex_fail = e.contains("Session(-8)")
                    || e.to_lowercase().contains("exchange encryption keys");
                if !kex_fail || attempt == 3 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250 * attempt as u64));
            }
        }
    }
    Err(last_err)
}

fn authenticate_session_once(
    host: &str,
    port: u16,
    username: &str,
    auth_type: &str,
    password: Option<&str>,
    private_key: Option<&str>,
    passphrase: Option<&str>,
    keepalive_secs: u32,
) -> Result<Session, String> {
    use std::net::ToSocketAddrs;

    // Validar material de llave antes de abrir TCP (error claro, sin handshake inútil).
    let key_material_early: Option<String> = if auth_type != "password" {
        let material = private_key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "Llave privada no configurada: falta el material en el perfil".to_string()
            })?;
        Some(material.to_string())
    } else {
        None
    };

    // connect_timeout: NO dejar SO_RCVTIMEO en el socket (eso mataba el PTY con "transport read").
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Error resolviendo {}:{}: {}", host, port, e))?
        .next()
        .ok_or_else(|| format!("No se pudo resolver {}:{}", host, port))?;
    let tcp = TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(15))
        .map_err(|e| format!("Error de conexión TCP: {}", e))?;
    let _ = tcp.set_nodelay(true);
    // Explicitamente sin timeout de lectura/escritura en el socket viviente.
    let _ = tcp.set_read_timeout(None);
    let _ = tcp.set_write_timeout(None);

    let mut sess = Session::new().map_err(|e| format!("Error al crear sesión SSH: {}", e))?;
    // Timeout solo para el handshake/auth; se apaga al terminar.
    sess.set_timeout(20_000);

    // Configuración modular de algoritmos criptográficos (KEX, Ciphers, HostKey y MAC)
    ssh_negotiation::configure_session_methods(&mut sess)?;

    sess.set_tcp_stream(tcp);
    sess.handshake()
        .map_err(|e| format!("Error en SSH Handshake: {}", e))?;

    // Keepalive SSH (libssh2): segundos entre paquetes; 0 = desactivado.
    let ka = if keepalive_secs == 0 { 60 } else { keepalive_secs };
    sess.set_keepalive(true, ka);

    if auth_type == "password" {
        let pwd = password.unwrap_or("");
        sess.userauth_password(username, pwd)
            .map_err(|e| format!("Error de autenticación por contraseña: {}", e))?;
    } else {
        let key_material = key_material_early
            .as_deref()
            .ok_or_else(|| {
                "Llave privada no configurada: falta el material en el perfil".to_string()
            })?;
        // libssh2 en Windows sin OpenSSL no expone userauth_pubkey_memory.
        // Materializar a temp efímero; la fuente de verdad es BD (private_key).
        let tmp_path = std::env::temp_dir().join(format!(
            "nekossh-key-{}.pem",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&tmp_path, key_material).map_err(|e| {
            format!(
                "Error al preparar llave privada temporal ({}): {}",
                tmp_path.display(),
                e
            )
        })?;
        let auth_result = sess.userauth_pubkey_file(username, None, &tmp_path, passphrase);
        let _ = std::fs::remove_file(&tmp_path);
        auth_result
            .map_err(|e| format!("Error de autenticación por llave privada: {}", e))?;
    }

    if !sess.authenticated() {
        return Err("Autenticación SSH fallida".to_string());
    }

    // Sesión interactiva: sin timeout libssh2 (0 = disabled).
    sess.set_timeout(0);
    Ok(sess)
}

// --- SSH Commands ---
#[tauri::command]
async fn start_ssh_session(
    app: AppHandle,
    terminal_id: String,
    host: String,
    port: u16,
    username: String,
    auth_type: String,
    password: Option<String>,
    private_key: Option<String>,
    passphrase: Option<String>,
    keepalive: Option<u32>,
    state: tauri::State<'_, SshConnections>,
) -> Result<(), String> {
    let state_clone = state.0.clone();
    let writers = state.1.clone();
    let term_id_clone = terminal_id.clone();
    let app_handle = app.clone();
    let keepalive_secs = keepalive.unwrap_or(60);

    tauri::async_runtime::spawn_blocking(move || {
        let app_handle_err = app_handle.clone();
        let term_id_err = term_id_clone.clone();

        let run_result = move || -> Result<(), String> {
            // Cerrar sesión previa de este terminal_id (reconexión limpia).
            writers.remove(&term_id_clone);
            {
                let mut conns = state_clone.lock().unwrap();
                remove_and_shutdown_ssh(&mut conns, &term_id_clone);
            }

            // UNA conexión TCP/SSH: PTY + SFTP (subsystem) como canales.
            // Prohibido un 2º login (en muchos VPS tumba la sesión interactiva).
            let sess = authenticate_session(
                &host,
                port,
                &username,
                &auth_type,
                password.as_deref(),
                private_key.as_deref(),
                passphrase.as_deref(),
                keepalive_secs,
            )?;

            let mut channel = sess
                .channel_session()
                .map_err(|e| format!("Error al abrir canal SSH: {}", e))?;

            channel
                .request_pty("xterm-256color", None, None)
                .map_err(|e| format!("Error al solicitar PTY: {}", e))?;

            channel
                .shell()
                .map_err(|e| format!("Error al iniciar shell: {}", e))?;

            // No bloqueante para el PTY; SFTP usará la misma Session sin cambiar este modo.
            sess.set_blocking(false);
            // Por si acaso: timeout 0 en sesión interactiva (evita "transport read" falso).
            sess.set_timeout(0);

            let live = Arc::new(Mutex::new(LiveSsh {
                session: sess,
                channel,
            }));

            {
                let mut conns = state_clone.lock().unwrap();
                conns.insert(term_id_clone.clone(), live.clone());
            }
            writers.insert(
                &term_id_clone,
                pty_writer::PtyWriter::spawn(
                    Arc::new(pty_writer::LiveSshSink::new(live.clone())),
                    pty_write_policy::PtyWritePolicy::default(),
                ),
            );

            let _ = app_handle.emit(
                "ssh-connected",
                SshStdoutPayload {
                    terminal_id: term_id_clone.clone(),
                    data: "".to_string(),
                },
            );

            let app_handle_read = app_handle.clone();
            let term_id_read = term_id_clone.clone();
            let state_read = state_clone.clone();
            let writers_read = writers.clone();

            std::thread::spawn(move || {
                let mut buf = [0; 4096];
                let mut close_reason: Option<String> = None;
                let mut last_ka = std::time::Instant::now();
                // Intervalo de keepalive SSH (libssh2). Errores soft no cierran la sesión:
                // el cierre real lo decide channel.read (EOF / transport).
                let ka_interval =
                    std::time::Duration::from_secs((keepalive_secs / 2).clamp(10, 30) as u64);
                loop {
                    let live_arc = {
                        let conns = state_read.lock().unwrap();
                        conns.get(&term_id_read).cloned()
                    };
                    let Some(live_arc) = live_arc else {
                        break;
                    };

                    let read_res = {
                        let mut live = live_arc.lock().unwrap();
                        if last_ka.elapsed() >= ka_interval {
                            // want_reply ya configurado en set_keepalive; ignore WouldBlock/soft.
                            let _ = live.session.keepalive_send();
                            last_ka = std::time::Instant::now();
                        }
                        live.channel.read(&mut buf)
                    };

                    match read_res {
                        Ok(0) => {
                            close_reason = Some("EOF del canal PTY (Ok(0))".to_string());
                            break;
                        }
                        Ok(n) => {
                            let output_str = String::from_utf8_lossy(&buf[..n]).into_owned();
                            emit_filtered_ssh_stdout(&app_handle_read, &term_id_read, output_str);
                        }
                        Err(e) => {
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut
                            {
                                // TimedOut no debería ocurrir con set_timeout(0) + sin SO_RCVTIMEO.
                                // Si aparece, no matar la sesión (evita falsos "transport read").
                                std::thread::sleep(std::time::Duration::from_millis(10));
                            } else {
                                close_reason = Some(format!("error de lectura PTY: {}", e));
                                break;
                            }
                        }
                    }
                }

                // Salida del loop: si aún estábamos en el mapa, fue EOF/error remoto → emitir.
                // Si `close_ssh_session` ya nos quitó, no emitir (evita banner amarillo al cerrar pestaña).
                let still_tracked = {
                    let mut conns = state_read.lock().unwrap();
                    conns.remove(&term_id_read).is_some()
                };

                if still_tracked {
                    writers_read.remove(&term_id_read);
                    let in_flight_sentinel = app_handle_read
                        .try_state::<ai::PtyTapRegistry>()
                        .and_then(|pty_taps| pty_taps.take_sentinel(&term_id_read));

                    if let Some(harness) = app_handle_read.try_state::<ai::HarnessRegistry>() {
                        let phase_after = harness.with_or_create(
                            &term_id_read,
                            ai::ExecutionMode::Strict,
                            |fsm| {
                                if let Some((_, ai::SentinelPurpose::PlanStep { command, .. })) =
                                    &in_flight_sentinel
                                {
                                    let _ = fsm.halt_on_error(
                                        command.clone(),
                                        -1,
                                        "Conexión SSH interrumpida mientras el paso estaba en ejecución. Verifica el servidor antes de reintentar o revertir.",
                                    );
                                }
                                let _ = fsm.pause_on_disconnect();
                                fsm.phase().clone()
                            },
                        );
                        let _ = app_handle_read.emit(
                            "ai-harness-phase-changed",
                            serde_json::json!({
                                "session_id": term_id_read,
                                "phase": phase_after,
                            }),
                        );
                    }
                    if let Some(transfers) = app_handle_read.try_state::<ActiveTransferRegistry>() {
                        transfers.cancel_for_terminal(&term_id_read);
                    }
                    if let (Some(edits), Some(watchers)) = (
                        app_handle_read.try_state::<SharedEditSessions>(),
                        app_handle_read.try_state::<EditWatchers>(),
                    ) {
                        disconnect_edit_sessions_for_terminal(
                            &app_handle_read,
                            &term_id_read,
                            &edits,
                            &watchers,
                            true,
                        );
                    }
                    let _ = app_handle_read.emit(
                        "ssh-closed",
                        SshClosedPayload {
                            terminal_id: term_id_read.clone(),
                            error: close_reason,
                        },
                    );
                }
            });

            Ok(())
        };

        if let Err(e) = run_result() {
            let _ = app_handle_err.emit(
                "ssh-error",
                SshClosedPayload {
                    terminal_id: term_id_err,
                    error: Some(e),
                },
            );
        }
    });

    Ok(())
}

pub(crate) fn emit_filtered_ssh_stdout(app: &AppHandle, terminal_id: &str, raw_output: String) {
    if let Some(pty_taps) = app.try_state::<ai::PtyTapRegistry>() {
        let filtered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pty_taps.process_chunk(terminal_id, &raw_output)
        }));
        let res = match filtered {
            Ok(r) => r,
            Err(_) => {
                eprintln!("[pty-reader] panic recuperado en process_chunk para {terminal_id}; emitiendo salida cruda");
                if !raw_output.is_empty() {
                    let _ = app.emit(
                        "ssh-stdout",
                        SshStdoutPayload {
                            terminal_id: terminal_id.to_string(),
                            data: raw_output,
                        },
                    );
                }
                return;
            }
        };
        if !res.visible_output.is_empty() {
            let _ = app.emit(
                "ssh-stdout",
                SshStdoutPayload {
                    terminal_id: terminal_id.to_string(),
                    data: res.visible_output,
                },
            );
        }
        if let Some(hint) = res.waiting_input_hint {
            let _ = app.emit(
                "ai-pty-waiting-input",
                serde_json::json!({
                    "terminal_id": terminal_id,
                    "hint": hint,
                }),
            );
        }
        let had_completion = res.sentinel_completed.is_some();
        if had_completion {
            // El script efímero (si lo hubo) ya se autoeliminó: no queda limpieza pendiente.
            if let Some(staged) = app.try_state::<ai::multiline_transport::StagedScriptRegistry>() {
                let _ = staged.take(terminal_id);
            }
        }
        if let Some(mut done) = res.sentinel_completed {
            done.captured_output = ai::SecretRedactor::redact(&done.captured_output);
            if let Some(harness) = app.try_state::<ai::HarnessRegistry>() {
                let phase_after = harness.with_or_create(
                    terminal_id,
                    ai::ExecutionMode::Strict,
                    |fsm| {
                        ai::apply_sentinel_completion_to_fsm(fsm, &done);
                        fsm.phase().clone()
                    },
                );
                done.updated_phase = Some(phase_after);
            }
            let _ = app.emit("ai-pty-command-finished", done);
        }
        if res.cwd_changed.is_some() || had_completion {
            if let Some(catalog) = app.try_state::<ai::ActiveShellsCatalog>() {
                let snap = catalog.get_snapshot(&pty_taps);
                let _ = app.emit("ai-shells-updated", snap);
            }
        }
    } else if !raw_output.is_empty() {
        let _ = app.emit(
            "ssh-stdout",
            SshStdoutPayload {
                terminal_id: terminal_id.to_string(),
                data: raw_output,
            },
        );
    }
}

/// Escribe en el PTY de `terminal_id` a través de su escritor serializado (orden FIFO).
/// La espera ocurre en un hilo bloqueante: nunca ocupa los workers async de Tauri.
pub(crate) async fn write_ssh_raw(
    state: &SshConnections,
    terminal_id: &str,
    data: &str,
) -> Result<(), String> {
    let writer = state
        .1
        .get(terminal_id)
        .ok_or_else(|| "No hay sesión SSH activa para esta terminal".to_string())?;
    let rx = writer.enqueue(data.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv()
            .unwrap_or_else(|_| Err(pty_writer::PTY_WRITER_CLOSED_ERROR.to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Escritura urgente fuera de la cola (p. ej. `Ctrl+C`), con presupuesto de espera corto.
pub(crate) async fn write_ssh_urgent(
    state: &SshConnections,
    terminal_id: &str,
    data: &str,
) -> Result<(), String> {
    let writer = state
        .1
        .get(terminal_id)
        .ok_or_else(|| "No hay sesión SSH activa para esta terminal".to_string())?;
    let payload = data.to_string();
    tauri::async_runtime::spawn_blocking(move || writer.write_urgent_blocking(&payload))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn write_ssh_input(
    terminal_id: String,
    data: String,
    state: tauri::State<'_, SshConnections>,
) -> Result<(), String> {
    let exists = {
        let connections = state.0.lock().unwrap();
        connections.contains_key(&terminal_id)
    };
    if !exists {
        return Ok(());
    }
    write_ssh_raw(&state, &terminal_id, &data).await
}

#[tauri::command]
async fn resize_ssh_pty(
    terminal_id: String,
    cols: u32,
    rows: u32,
    state: tauri::State<'_, SshConnections>,
) -> Result<(), String> {
    let live_arc = {
        let connections = state.0.lock().unwrap();
        connections.get(&terminal_id).cloned()
    };
    let Some(live_arc) = live_arc else {
        return Ok(());
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut live = live_arc.lock().unwrap_or_else(|e| e.into_inner());
        live.channel
            .request_pty_size(cols, rows, None, None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn close_ssh_session(
    app: AppHandle,
    terminal_id: String,
    state: tauri::State<'_, SshConnections>,
    edits: tauri::State<'_, SharedEditSessions>,
    watchers: tauri::State<'_, EditWatchers>,
    transfers: tauri::State<'_, ActiveTransferRegistry>,
    pty_taps: tauri::State<'_, ai::PtyTapRegistry>,
    ai_cancels: tauri::State<'_, ai::AiTurnCancelRegistry>,
    ai_feeds: tauri::State<'_, ai::AiUiFeedRegistry>,
    harness: tauri::State<'_, ai::HarnessRegistry>,
) -> Result<(), String> {
    ai_cancels.cancel_session(&terminal_id);
    pty_taps.remove_session(&terminal_id);
    ai_feeds.clear(&terminal_id);
    harness.remove(&terminal_id);
    transfers.cancel_for_terminal(&terminal_id);
    disconnect_edit_sessions_for_terminal(&app, &terminal_id, &edits, &watchers, true);
    state.1.remove(&terminal_id);
    // Sacar la Session del mapa sin retener el lock global durante la espera acotada.
    let taken = {
        let mut connections = state.0.lock().unwrap();
        connections.remove(&terminal_id)
    };
    if let Some(live_arc) = taken {
        tauri::async_runtime::spawn_blocking(move || {
            shutdown_live_ssh_bounded(&live_arc);
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn get_remote_sys_info(
    app: AppHandle,
    terminal_id: String,
    state: tauri::State<'_, SshConnections>,
) -> Result<String, String> {
    let live_arc = {
        let connections = state.0.lock().unwrap();
        connections.get(&terminal_id).cloned()
    };
    let Some(live_arc) = live_arc else {
        return Err("No active connection session found".to_string());
    };

    let cmd = "cat /proc/stat && free -b && df -B1 / && cat /proc/uptime && cat /proc/net/dev && (ps -eo %cpu,%mem,comm --sort=-%cpu | head -n 4 || true)";
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        external_edit::exec_remote_command_blocking(
            &app,
            &terminal_id,
            &live_arc,
            cmd,
            std::time::Duration::from_secs(3),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if outcome.exit_code != 0 {
        return Err(format!("Command exited with error code {}: {}", outcome.exit_code, outcome.stderr));
    }

    Ok(outcome.stdout)
}

/// Cierra canal PTY + desconecta la Session. Best-effort; no propaga errores.
fn shutdown_live_ssh(live: &mut LiveSsh) {
    let _ = live.channel.close();
    let _ = live
        .session
        .disconnect(None, "NekoSSH session closed", None);
}

const SHUTDOWN_LOCK_ATTEMPTS: u32 = 50;
const SHUTDOWN_LOCK_RETRY_MS: u64 = 10;

/// Ejecuta `f` sobre el valor protegido si el mutex se libera dentro de la espera acotada.
/// Nunca bloquea indefinidamente: si no se obtiene, devuelve `false` y se descarta.
fn with_bounded_lock<T>(
    arc: &Arc<Mutex<T>>,
    attempts: u32,
    retry: std::time::Duration,
    f: impl FnOnce(&mut T),
) -> bool {
    for _ in 0..attempts {
        match arc.try_lock() {
            Ok(mut guard) => {
                f(&mut guard);
                return true;
            }
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                f(&mut poisoned.into_inner());
                return true;
            }
            Err(std::sync::TryLockError::WouldBlock) => std::thread::sleep(retry),
        }
    }
    false
}

/// Apaga una Session con espera acotada (~500 ms). Si el mutex sigue retenido por una
/// operación degradada, se descarta sin bloquear: el lector PTY sale al no hallarla en el mapa.
fn shutdown_live_ssh_bounded(live_arc: &Arc<Mutex<LiveSsh>>) {
    let _ = with_bounded_lock(
        live_arc,
        SHUTDOWN_LOCK_ATTEMPTS,
        std::time::Duration::from_millis(SHUTDOWN_LOCK_RETRY_MS),
        shutdown_live_ssh,
    );
}

/// Quita `terminal_id` del mapa y apaga la Session. Idempotente si no existe.
/// Devuelve `true` si había una sesión viva.
fn remove_and_shutdown_ssh(
    connections: &mut HashMap<String, Arc<Mutex<LiveSsh>>>,
    terminal_id: &str,
) -> bool {
    let Some(live_arc) = connections.remove(terminal_id) else {
        return false;
    };
    shutdown_live_ssh_bounded(&live_arc);
    true
}

/// Cierra todas las Sessions del mapa (salida de app / cerrar todas).
fn close_all_ssh_connections(connections: &mut HashMap<String, Arc<Mutex<LiveSsh>>>) {
    let ids: Vec<String> = connections.keys().cloned().collect();
    for id in ids {
        remove_and_shutdown_ssh(connections, &id);
    }
}

pub(crate) fn is_would_block_ssh(err: &ssh2::Error) -> bool {
    let msg = err.to_string();
    msg.contains("WouldBlock")
        || msg.contains("would block")
        || err.code() == ssh2::ErrorCode::Session(-37)
}

/// Lista un directorio vía SFTP en la **misma** Session del PTY (canal subsystem).
/// No usa set_blocking(true). Entre reintentos bombea el PTY y reemite stdout
/// para no perder output (libssh2 multiplex + non-blocking).
#[tauri::command]
async fn sftp_list_dir(
    app: AppHandle,
    terminal_id: String,
    path: String,
    state: tauri::State<'_, SshConnections>,
) -> Result<Vec<SftpDirEntry>, String> {
    let live_arc = {
        let map = state.0.lock().unwrap();
        map.get(&terminal_id)
            .cloned()
            .ok_or_else(|| "No hay sesión SSH para esta terminal".to_string())?
    };
    let term_id = terminal_id.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let list_path = if path.is_empty() {
            ".".to_string()
        } else {
            path
        };

        let mut pump_buf = [0u8; 4096];

        let emit_pump = |data: &[u8]| {
            if data.is_empty() {
                return;
            }
            let _ = app.emit(
                "ssh-stdout",
                SshStdoutPayload {
                    terminal_id: term_id.clone(),
                    data: String::from_utf8_lossy(data).into_owned(),
                },
            );
        };

        // Abrir SFTP: reintentar WouldBlock + bombear PTY (mismo socket SSH).
        let sftp = {
            let mut attempts = 0;
            loop {
                let open_res = {
                    let mut live = live_arc.lock().unwrap();
                    let mut pumped = Vec::new();
                    loop {
                        match live.channel.read(&mut pump_buf) {
                            Ok(0) => break,
                            Ok(n) => pumped.extend_from_slice(&pump_buf[..n]),
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                            Err(_) => break,
                        }
                    }
                    let res = live.session.sftp();
                    (res, pumped)
                };
                emit_pump(&open_res.1);
                match open_res.0 {
                    Ok(s) => break s,
                    Err(e) => {
                        if attempts < 200 && is_would_block_ssh(&e) {
                            attempts += 1;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        return Err(format!("Error al abrir SFTP: {}", e));
                    }
                }
            }
        };

        let entries = {
            let mut attempts = 0;
            loop {
                let read_res = {
                    let mut live = live_arc.lock().unwrap();
                    let mut pumped = Vec::new();
                    loop {
                        match live.channel.read(&mut pump_buf) {
                            Ok(0) => break,
                            Ok(n) => pumped.extend_from_slice(&pump_buf[..n]),
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                            Err(_) => break,
                        }
                    }
                    let res = sftp.readdir(FsPath::new(&list_path));
                    (res, pumped)
                };
                emit_pump(&read_res.1);
                match read_res.0 {
                    Ok(e) => break e,
                    Err(e) => {
                        if attempts < 200 && is_would_block_ssh(&e) {
                            attempts += 1;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        return Err(format!("Error al listar {}: {}", list_path, e));
                    }
                }
            }
        };
        drop(sftp);

        let mut result = Vec::new();
        for (entry_path, stat) in entries {
            let name = entry_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| entry_path.to_string_lossy().into_owned());
            if name == "." || name == ".." {
                continue;
            }
            let full = if list_path == "." {
                join_remote_path("", &name)
            } else {
                join_remote_path(&list_path, &name)
            };
            result.push(SftpDirEntry {
                name,
                path: full,
                is_dir: stat.is_dir(),
                size: stat.size.unwrap_or(0),
            });
        }
        result.sort_by(|a, b| match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ssh_cd(
    terminal_id: String,
    path: String,
    state: tauri::State<'_, SshConnections>,
) -> Result<String, String> {
    let quoted = shell_quote(&path);
    let cmd = format!("cd {}\r", quoted);
    // Escribir cd en el PTY vía el escritor serializado. Devolvemos `path` (el cwd del shell
    // interactivo no se obtiene con un exec "pwd" aparte: ese canal no comparte el cwd del PTY).
    write_ssh_raw(&state, &terminal_id, &cmd)
        .await
        .map_err(|e| {
            if e.contains("No hay sesión SSH activa") {
                "No hay sesión SSH para esta terminal".to_string()
            } else {
                e
            }
        })?;
    Ok(path)
}

#[tauri::command]
async fn sftp_scan_local_upload_items(
    paths: Vec<String>,
) -> Result<upload_scan::LocalUploadPlan, String> {
    tauri::async_runtime::spawn_blocking(move || upload_scan::scan_local_upload_items(&paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_snippet_categories(app: AppHandle) -> Result<Vec<snippets::SnippetCategory>, String> {
    let conn = get_db_conn(&app)?;
    snippets::ensure_snippet_seed(&conn)?;
    snippets::list_categories(&conn)
}

#[tauri::command]
fn create_snippet_category(app: AppHandle, name: String) -> Result<snippets::SnippetCategory, String> {
    let conn = get_db_conn(&app)?;
    snippets::create_category(&conn, &name)
}

#[tauri::command]
fn delete_snippet_category(app: AppHandle, id: i64) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    snippets::delete_category(&conn, id)
}

#[tauri::command]
fn list_snippets_cmd(
    app: AppHandle,
    category_id: Option<i64>,
    query: Option<String>,
) -> Result<Vec<snippets::Snippet>, String> {
    let conn = get_db_conn(&app)?;
    snippets::ensure_snippet_seed(&conn)?;
    snippets::list_snippets(&conn, category_id, query.as_deref())
}

#[tauri::command]
fn create_snippet_cmd(
    app: AppHandle,
    category_id: i64,
    title: String,
    body: String,
) -> Result<snippets::Snippet, String> {
    let conn = get_db_conn(&app)?;
    snippets::create_snippet(&conn, category_id, &title, &body)
}

#[tauri::command]
fn update_snippet_cmd(
    app: AppHandle,
    id: i64,
    category_id: i64,
    title: String,
    body: String,
) -> Result<snippets::Snippet, String> {
    let conn = get_db_conn(&app)?;
    snippets::update_snippet(&conn, id, category_id, &title, &body)
}

#[tauri::command]
fn delete_snippet_cmd(app: AppHandle, id: i64) -> Result<(), String> {
    let conn = get_db_conn(&app)?;
    snippets::delete_snippet(&conn, id)
}

#[tauri::command]
fn ensure_snippet_seed_cmd(app: AppHandle) -> Result<bool, String> {
    let conn = get_db_conn(&app)?;
    snippets::ensure_snippet_seed(&conn)
}

// --- App Entry Point ---
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let migrations = vec![
        Migration {
            version: 1,
            description: "initial_schema",
            sql: include_str!("../migrations/001_initial_schema.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 2,
            description: "connection_folders",
            sql: include_str!("../migrations/002_connection_folders.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 3,
            description: "app_preferences",
            sql: include_str!("../migrations/003_app_preferences.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 4,
            description: "snippets",
            sql: include_str!("../migrations/004_snippets.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 5,
            description: "auth_private_key",
            sql: include_str!("../migrations/005_auth_private_key.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 6,
            description: "theme_wallpapers",
            sql: include_str!("../migrations/006_theme_wallpapers.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 7,
            description: "notes",
            sql: include_str!("../migrations/007_notes.sql"),
            kind: MigrationKind::Up,
        },
    ];

    let (edit_sessions, edit_watchers) = manage_edit_state();

    let app = tauri::Builder::default()
        .manage(SshConnections(
            Arc::new(Mutex::new(HashMap::new())),
            pty_writer::PtyWriterRegistry::new(),
        ))
        .manage(ActiveTransferRegistry::new())
        .manage(edit_sessions)
        .manage(edit_watchers)
        .manage(ai::HarnessRegistry::new())
        .manage(ai::AiTurnCancelRegistry::new())
        .manage(ai::PtyTapRegistry::new())
        .manage(ai::ActiveShellsCatalog::new())
        .manage(ai::AiUiFeedRegistry::new())
        .manage(ai::AiSelectionQueue::new())
        .manage(ai::multiline_transport::StagedScriptRegistry::new())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let app_handle = window.app_handle();
                if window.label() == "main" {
                    if let Some(ai_cancels) = app_handle.try_state::<ai::AiTurnCancelRegistry>() {
                        ai_cancels.cancel_all();
                    }
                    if let Some(copilot) =
                        app_handle.get_webview_window(ai::commands::AI_COPILOT_WINDOW_LABEL)
                    {
                        let _ = copilot.close();
                    }
                } else if window.label() == ai::commands::AI_COPILOT_WINDOW_LABEL {
                    ai::commands::cleanup_on_copilot_window_closed(&app_handle);
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations("sqlite:nekossh.db", migrations)
                .build(),
        )
        .setup(|app| {
            migrate_legacy_bundle_data(app.handle()).map_err(|e| {
                eprintln!("[migrate] {e}");
                e
            })?;
            sweep_orphans_on_startup(&app.handle());
            if let Ok(conn) = get_db_conn(&app.handle()) {
                if let Ok(prefs) = ai::preferences::get_ai_preferences(&conn) {
                    if let Some(pty_taps) = app.try_state::<ai::PtyTapRegistry>() {
                        pty_taps.set_max_capture_lines(prefs.context_max_lines);
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            get_remote_sys_info,
            list_folders,
            create_folder,
            update_folder,
            delete_folder,
            get_folder_connection_count,
            get_profiles,
            create_profile,
            update_profile,
            delete_profile,
            start_ssh_session,
            write_ssh_input,
            resize_ssh_pty,
            close_ssh_session,
            sftp_list_dir,
            ssh_cd,
            sftp_scan_local_upload_items,
            get_preferred_external_editor_cmd,
            set_preferred_external_editor_cmd,
            probe_external_edit,
            sftp_download_file,
            sftp_pick_download_path,
            sftp_download_file_with_progress,
            sftp_upload_file,
            sftp_ensure_remote_dir,
            sftp_cancel_transfer,
            start_external_edit,
            confirm_edit_upload,
            edit_session_upload_with_sudo,
            dismiss_edit_change,
            stop_external_edit,
            sftp_copy_between_sessions,
            sftp_read_remote_history_paged,
            list_snippet_categories,
            create_snippet_category,
            delete_snippet_category,
            list_snippets_cmd,
            create_snippet_cmd,
            update_snippet_cmd,
            delete_snippet_cmd,
            ensure_snippet_seed_cmd,
            get_notes_cmd,
            create_note_cmd,
            update_note_cmd,
            delete_note_cmd,
            get_theme_wallpaper_cmd,
            set_theme_wallpaper_file_cmd,
            set_theme_wallpaper_bytes_cmd,
            set_theme_wallpaper_data_url_cmd,
            set_theme_wallpaper_url_cmd,
            set_theme_wallpaper_opacity_cmd,
            clear_theme_wallpaper_cmd,
            ai::commands::get_harness_phase_cmd,
            ai::commands::start_harness_recon_cmd,
            ai::commands::validate_recon_command_cmd,
            ai::commands::audit_command_risk_cmd,
            ai::commands::redact_secrets_cmd,
            ai::commands::get_ai_preferences_cmd,
            ai::commands::set_ai_preferences_cmd,
            ai::commands::reset_ai_preferences_cmd,
            ai::commands::pause_harness_on_disconnect_cmd,
            ai::commands::resume_harness_on_reconnect_cmd,
            ai::commands::probe_ai_driver_health_cmd,
            ai::commands::list_ai_models_cmd,
            ai::commands::run_ai_harness_turn_cmd,
            ai::commands::cancel_ai_turn_cmd,
            ai::commands::open_or_focus_ai_copilot_window_cmd,
            ai::commands::set_ai_window_always_on_top_cmd,
            ai::commands::notify_ai_theme_changed_cmd,
            ai::commands::sync_active_shells_cmd,
            ai::commands::get_active_shells_cmd,
            ai::commands::set_pty_listening_cmd,
            ai::commands::seed_pty_visible_screen_cmd,
            ai::commands::get_pty_context_snapshot_cmd,
            ai::commands::insert_ai_command_to_pty_cmd,
            ai::commands::send_selection_to_ai_cmd,
            ai::commands::take_pending_ai_selection_cmd,
            ai::commands::execute_ai_readonly_step_cmd,
            ai::commands::execute_ai_command_cmd,
            ai::commands::approve_harness_plan_cmd,
            ai::commands::execute_ai_plan_step_cmd,
            ai::commands::interrupt_ai_pty_step_cmd,
            ai::commands::retry_halted_step_cmd,
            ai::commands::execute_ai_rollback_step_cmd,
            ai::commands::cancel_harness_mission_cmd,
            ai::commands::get_ai_feed_cmd,
            ai::commands::append_ai_feed_cmd,
            ai::commands::get_ai_session_ui_state_cmd,
            ai::commands::save_ai_session_ui_state_cmd,
            ai::commands::clear_ai_conversation_cmd,
            ai::commands::export_ai_session_markdown_cmd
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        // Al salir o al pedir salida: cancelar transferencias SFTP activas, limpiar .nekossh.part locales y cerrar Sessions SSH vivas.
        match event {
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                if let Some(ai_cancels) = app_handle.try_state::<ai::AiTurnCancelRegistry>() {
                    ai_cancels.cancel_all();
                }
                if let Some(transfers) = app_handle.try_state::<ActiveTransferRegistry>() {
                    transfers.cancel_all_and_cleanup_local_parts();
                }
                if let Some(state) = app_handle.try_state::<SshConnections>() {
                    // Cierre no bloqueante de escritores: libera trabajos pendientes con error.
                    state.1.close_all();
                    let ids: Vec<String> = {
                        let conns = state.0.lock().unwrap();
                        conns.keys().cloned().collect()
                    };
                    if let (Some(edits), Some(watchers)) = (
                        app_handle.try_state::<SharedEditSessions>(),
                        app_handle.try_state::<EditWatchers>(),
                    ) {
                        for id in &ids {
                            disconnect_edit_sessions_for_terminal(
                                app_handle, id, &edits, &watchers, false,
                            );
                        }
                    }
                    let mut conns = state.0.lock().unwrap();
                    close_all_ssh_connections(&mut conns);
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile(name: &str) -> ConnectionProfile {
        ConnectionProfile {
            id: None,
            folder_id: None,
            name: name.to_string(),
            host: "192.168.1.10".to_string(),
            port: 22,
            username: "neko".to_string(),
            auth_type: "password".to_string(),
            password: Some("secret".to_string()),
            private_key: None,
            passphrase: None,
            keepalive: 60,
            tunnel_type: "none".to_string(),
            tunnel_local_port: None,
            tunnel_dest: None,
        }
    }

    fn open_test_db() -> Connection {
        let conn = Connection::open_in_memory().expect("abrir sqlite en memoria");
        init_schema(&conn).expect("inicializar esquema");
        conn
    }

    #[test]
    fn crea_lista_y_elimina_perfil() {
        let mut conn = open_test_db();
        let id = create_profile_in_db(&mut conn, &sample_profile("lab")).expect("crear");
        assert!(id > 0);

        let profiles = list_profiles_from_db(&conn).expect("listar");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "lab");
        assert_eq!(profiles[0].auth_type, "password");
        assert_eq!(profiles[0].password.as_deref(), Some("secret"));
        assert!(profiles[0].folder_id.is_some());

        delete_profile_in_db(&conn, id).expect("eliminar");
        let after = list_profiles_from_db(&conn).expect("listar vacío");
        assert!(after.is_empty());
    }

    #[test]
    fn actualiza_perfil_y_credenciales() {
        let mut conn = open_test_db();
        let id = create_profile_in_db(&mut conn, &sample_profile("old")).expect("crear");
        let general_id = default_folder_id(&conn).expect("general");

        let mut updated = sample_profile("new-name");
        updated.id = Some(id);
        updated.folder_id = Some(general_id);
        updated.host = "10.0.0.5".to_string();
        updated.auth_type = "key".to_string();
        updated.password = None;
        updated.private_key = Some(
            "-----BEGIN OPENSSH PRIVATE KEY-----\nTEST_KEY_MATERIAL\n-----END OPENSSH PRIVATE KEY-----\n"
                .to_string(),
        );
        updated.passphrase = Some("frase".to_string());
        updated.tunnel_type = "dynamic".to_string();
        updated.tunnel_local_port = Some(1080);
        updated.tunnel_dest = None;

        update_profile_in_db(&mut conn, &updated).expect("actualizar");

        let profiles = list_profiles_from_db(&conn).expect("listar");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "new-name");
        assert_eq!(profiles[0].host, "10.0.0.5");
        assert_eq!(profiles[0].auth_type, "key");
        assert_eq!(
            profiles[0].private_key.as_deref(),
            Some(
                "-----BEGIN OPENSSH PRIVATE KEY-----\nTEST_KEY_MATERIAL\n-----END OPENSSH PRIVATE KEY-----\n"
            )
        );
        assert_eq!(profiles[0].tunnel_type, "dynamic");
        assert_eq!(profiles[0].tunnel_local_port, Some(1080));
        assert_eq!(profiles[0].folder_id, Some(general_id));
    }

    #[test]
    fn conserva_private_key_pem_en_round_trip() {
        let mut conn = open_test_db();
        let mut profile = sample_profile("key-host");
        profile.auth_type = "key".to_string();
        profile.password = None;
        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nABC123\n-----END OPENSSH PRIVATE KEY-----\n";
        profile.private_key = Some(pem.to_string());
        let id = create_profile_in_db(&mut conn, &profile).expect("crear");

        let listed = list_profiles_from_db(&conn).expect("listar");
        assert_eq!(listed[0].id, Some(id));
        assert_eq!(listed[0].private_key.as_deref(), Some(pem));

        // Actualizar sin tocar la llave debe conservar el PEM
        let mut updated = listed[0].clone();
        updated.name = "key-host-renamed".to_string();
        update_profile_in_db(&mut conn, &updated).expect("actualizar");
        let after = list_profiles_from_db(&conn).expect("listar");
        assert_eq!(after[0].name, "key-host-renamed");
        assert_eq!(after[0].private_key.as_deref(), Some(pem));
    }

    #[test]
    fn schema_renombra_key_path_a_private_key() {
        let conn = Connection::open_in_memory().expect("mem");
        conn.execute_batch(include_str!("../migrations/001_initial_schema.sql"))
            .expect("001");
        ensure_auth_private_key_column(&conn).expect("rename");
        let mut stmt = conn
            .prepare("PRAGMA table_info(auth_credentials)")
            .expect("pragma");
        let cols: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .expect("map")
            .map(|r| r.expect("col"))
            .collect();
        assert!(cols.iter().any(|c| c == "private_key"));
        assert!(!cols.iter().any(|c| c == "key_path"));
    }

    #[test]
    fn eliminar_perfil_cascada_credenciales() {
        let mut conn = open_test_db();
        let id = create_profile_in_db(&mut conn, &sample_profile("cascade")).expect("crear");
        delete_profile_in_db(&conn, id).expect("eliminar");

        let cred_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM auth_credentials WHERE profile_id = ?1",
                [id],
                |row| row.get(0),
            )
            .expect("contar credenciales");
        assert_eq!(cred_count, 0);
    }

    #[test]
    fn carpeta_crud_y_conexion_en_carpeta() {
        let mut conn = open_test_db();
        let folders = list_folders_from_db(&conn).expect("listar folders");
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "General");

        let prod_id = create_folder_in_db(&conn, "Production", 1).expect("crear folder");
        update_folder_in_db(&conn, prod_id, "Prod").expect("rename");

        let mut profile = sample_profile("vps");
        profile.folder_id = Some(prod_id);
        let pid = create_profile_in_db(&mut conn, &profile).expect("crear en folder");
        let listed = list_profiles_from_db(&conn).expect("listar");
        assert_eq!(listed[0].folder_id, Some(prod_id));
        assert_eq!(count_profiles_in_folder(&conn, prod_id).unwrap(), 1);

        delete_folder_in_db(&conn, prod_id).expect("cascade delete folder");
        assert!(list_profiles_from_db(&conn).unwrap().is_empty());
        let _ = pid;
        // Idempotent delete
        delete_folder_in_db(&conn, prod_id).expect("idempotent");
    }

    #[test]
    fn migracion_backfill_profiles_sin_folder() {
        let conn = Connection::open_in_memory().expect("mem");
        conn.execute_batch(include_str!("../migrations/001_initial_schema.sql"))
            .expect("001");
        conn.execute(
            "INSERT INTO profiles (name, host, port, username, keepalive) VALUES ('legacy', '1.1.1.1', 22, 'u', 60)",
            [],
        )
        .expect("legacy profile");
        ensure_auth_private_key_column(&conn).expect("private_key");
        ensure_connection_folders_schema(&conn).expect("folders schema");
        let profiles = list_profiles_from_db(&conn).expect("list");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "legacy");
        assert!(profiles[0].folder_id.is_some());
    }

    #[test]
    fn rechaza_auth_por_llave_sin_private_key() {
        let err = match authenticate_session_once(
            "127.0.0.1",
            1,
            "neko",
            "key",
            None,
            None,
            None,
            60,
        ) {
            Ok(_) => panic!("debe fallar sin material"),
            Err(e) => e,
        };
        assert!(
            err.contains("Llave privada no configurada"),
            "mensaje inesperado: {err}"
        );

        let err_empty = match authenticate_session_once(
            "127.0.0.1",
            1,
            "neko",
            "key",
            None,
            Some("   "),
            None,
            60,
        ) {
            Ok(_) => panic!("debe fallar con material vacío"),
            Err(e) => e,
        };
        assert!(
            err_empty.contains("Llave privada no configurada"),
            "mensaje inesperado: {err_empty}"
        );
    }

    #[test]
    fn close_all_ssh_on_empty_map_is_noop() {
        let mut map: HashMap<String, Arc<Mutex<LiveSsh>>> = HashMap::new();
        close_all_ssh_connections(&mut map);
        assert!(map.is_empty());
    }

    #[test]
    fn remove_missing_session_is_idempotent() {
        let mut map: HashMap<String, Arc<Mutex<LiveSsh>>> = HashMap::new();
        assert!(!remove_and_shutdown_ssh(&mut map, "term-missing"));
        assert!(map.is_empty());
        // Segunda llamada sigue siendo no-op
        assert!(!remove_and_shutdown_ssh(&mut map, "term-missing"));
    }

    #[test]
    fn espera_acotada_no_bloquea_con_mutex_retenido_por_otro_hilo() {
        let arc = Arc::new(Mutex::new(0u32));
        let holder = arc.clone();
        let (tx_locked, rx_locked) = std::sync::mpsc::channel();
        let (tx_release, rx_release) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::spawn(move || {
            let _guard = holder.lock().unwrap();
            tx_locked.send(()).unwrap();
            let _ = rx_release.recv();
        });
        rx_locked.recv().unwrap();

        let started = std::time::Instant::now();
        let applied = with_bounded_lock(&arc, 20, std::time::Duration::from_millis(10), |v| *v += 1);
        let elapsed = started.elapsed();
        assert!(!applied);
        assert!(elapsed < std::time::Duration::from_millis(600), "tardó {:?}", elapsed);

        tx_release.send(()).unwrap();
        handle.join().unwrap();
        assert!(with_bounded_lock(&arc, 20, std::time::Duration::from_millis(1), |v| *v += 1));
        assert_eq!(*arc.lock().unwrap(), 1);
    }
}
