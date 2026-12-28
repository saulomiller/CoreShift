//! Sistema de logs estruturados em área privada local com rotação automática e ring buffer em memória.
use std::{
    collections::VecDeque,
    fmt, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 1024 * 1024; // 1 MiB por arquivo (máx. 2 MiB com .prev.log)
const RING_CAPACITY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Debug => f.write_str("DEBUG"),
            Self::Info => f.write_str("INFO"),
            Self::Warn => f.write_str("WARN"),
            Self::Error => f.write_str("ERROR"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub timestamp_utc: String,
    pub level: LogLevel,
    pub category: &'static str,
    pub message: String,
}

impl LogEntry {
    pub fn format_line(&self) -> String {
        format!(
            "{} [{}] [{}] {}",
            self.timestamp_utc, self.level, self.category, self.message
        )
    }
}

/// Converte UNIX timestamp em ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SS.mmmZ`) sem crates externos.
pub fn format_utc_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_utc_from_millis(dur.as_millis() as u64)
}

pub fn format_utc_from_millis(total_ms: u64) -> String {
    let ms = total_ms % 1000;
    let total_secs = total_ms / 1000;
    let secs_of_day = total_secs % 86_400;
    let days = (total_secs / 86_400) as i64;

    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let sec = secs_of_day % 60;

    // Algoritmo de Howard Hinnant para converter dias desde 1970-01-01 em (ano, mês, dia).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{ms:03}Z")
}

// Mensagens de erro de ferramentas externas podem incluir caminhos com espaços.
// Omitir a mensagem inteira evita deixar parte do caminho na memória ou no arquivo.
fn public_message(message: &str) -> String {
    let has_network_path = message.match_indices(r"\\").any(|(pos, _)| {
        // Identificadores GDI de monitor são úteis para diagnosticar a restauração.
        !message[pos..].starts_with(r"\\.\DISPLAY")
    });
    if has_network_path
        || message.contains(r":\")
        || message.contains(":/")
        || message.contains("//")
        || message.contains("perfil=")
    {
        return "[detalhes privados omitidos]".into();
    }
    message.replace(['\r', '\n'], " ")
}

struct LoggerInner {
    path: Option<PathBuf>,
    ring: VecDeque<LogEntry>,
    error_count: usize,
    warn_count: usize,
}

impl LoggerInner {
    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            ring: VecDeque::with_capacity(RING_CAPACITY),
            error_count: 0,
            warn_count: 0,
        }
    }

    fn rotate_if_needed(path: &Path) {
        if let Ok(meta) = fs::metadata(path)
            && meta.len() >= MAX_LOG_BYTES
        {
            let prev = path.with_extension("prev.log");
            let _ = fs::remove_file(&prev);
            let _ = fs::rename(path, prev);
        }
    }

    fn record(&mut self, level: LogLevel, category: &'static str, message: String) {
        let entry = LogEntry {
            timestamp_utc: format_utc_now(),
            level,
            category,
            message: public_message(&message),
        };
        match level {
            LogLevel::Error => self.error_count += 1,
            LogLevel::Warn => self.warn_count += 1,
            _ => {}
        }
        let line = entry.format_line();
        if self.ring.len() == RING_CAPACITY {
            self.ring.pop_front();
        }
        self.ring.push_back(entry);

        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            Self::rotate_if_needed(path);
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(file, "{line}");
            }
        }
    }
}

pub struct FileLogger {
    inner: Mutex<LoggerInner>,
}

impl FileLogger {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            inner: Mutex::new(LoggerInner::new(path)),
        }
    }

    pub fn log(&self, level: LogLevel, category: &'static str, message: impl Into<String>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.record(level, category, message.into());
        }
    }

    pub fn recent(&self, limit: usize) -> Vec<LogEntry> {
        let Ok(guard) = self.inner.lock() else {
            return Vec::new();
        };
        let skip = guard.ring.len().saturating_sub(limit);
        guard.ring.iter().skip(skip).cloned().collect()
    }

    pub fn counts(&self) -> (usize, usize) {
        let Ok(guard) = self.inner.lock() else {
            return (0, 0);
        };
        (guard.warn_count, guard.error_count)
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.inner.lock().ok().and_then(|g| g.path.clone())
    }
}

static GLOBAL_LOGGER: OnceLock<FileLogger> = OnceLock::new();

pub fn init_global(path: Option<PathBuf>) -> &'static FileLogger {
    GLOBAL_LOGGER.get_or_init(|| FileLogger::new(path))
}

pub fn global() -> &'static FileLogger {
    GLOBAL_LOGGER.get_or_init(|| FileLogger::new(None))
}

pub fn info(category: &'static str, message: impl Into<String>) {
    global().log(LogLevel::Info, category, message);
}

pub fn warn(category: &'static str, message: impl Into<String>) {
    global().log(LogLevel::Warn, category, message);
}

pub fn error(category: &'static str, message: impl Into<String>) {
    global().log(LogLevel::Error, category, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_timestamp_correctly() {
        assert_eq!(format_utc_from_millis(0), "1970-01-01T00:00:00.000Z");
        // 2026-12-26T00:00:00.123Z
        let days_2026_12_26 = 20_813u64;
        let ms = days_2026_12_26 * 86_400 * 1000 + 123;
        assert_eq!(format_utc_from_millis(ms), "2026-12-26T00:00:00.123Z");
    }

    #[test]
    fn omits_private_details_from_memory_and_disk() {
        let path = std::env::temp_dir().join(format!(
            "coreshift-privacy-{}-{}.log",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let logger = FileLogger::new(Some(path.clone()));
        let private = [
            r"sessao iniciada | perfil=exe:d:\Pasta Secreta\jogo.exe | modo=ativo",
            "recuperacao | perfil=name:Nome reservado",
            r"falha ao abrir \\servidor\privado\arquivo",
            r"caminho longo \\?\D:\reservado\jogo.exe",
            "falha:\r\nD:/Pasta Secreta/arquivo de log",
        ];
        for message in private {
            logger.log(LogLevel::Warn, "privacy", message);
        }
        let recent = logger.recent(private.len());
        let disk = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(recent.len(), private.len());
        assert_eq!(disk.lines().count(), private.len());
        assert_eq!(logger.counts(), (private.len(), 0));
        for (entry, line) in recent.iter().zip(disk.lines()) {
            assert_eq!(entry.message, "[detalhes privados omitidos]");
            assert_eq!(line, entry.format_line());
        }
    }

    #[test]
    fn preserves_display_diagnostics_on_one_line() {
        let logger = FileLogger::new(None);
        logger.log(LogLevel::Info, "display", "monitor=\\\\.\\DISPLAY2\nmodo=1920x1080");
        assert_eq!(logger.recent(1)[0].message, r"monitor=\\.\DISPLAY2 modo=1920x1080");
    }

    #[test]
    fn writes_structured_lines_and_tracks_warn_error_counts() {
        let dir = std::env::temp_dir().join(format!(
            "coreshift-log-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("coreshift.log");
        let logger = FileLogger::new(Some(path.clone()));
        logger.log(LogLevel::Info, "startup", "CoreShift iniciado");
        logger.log(LogLevel::Warn, "resources", "divergencia externa CPU");
        logger.log(LogLevel::Error, "display", "falha ao aplicar modo");

        assert_eq!(logger.counts(), (1, 1));
        assert_eq!(logger.recent(10).len(), 3);
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("[INFO] [startup] CoreShift iniciado"));
        assert!(content.contains("[WARN] [resources] divergencia externa CPU"));
        assert!(content.contains("[ERROR] [display] falha ao aplicar modo"));

        let _ = fs::remove_dir_all(&dir);
    }
}
