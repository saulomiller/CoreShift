//! Diário durável de recuperação gravado antes de qualquer alteração de vídeo.
use crate::profiles::{DisplayMode, MonitorId, normalize_exe_path};
use std::{
    fmt, fs,
    io::{self, Write},
    path::PathBuf,
};

/// Identidade única de uma execução de processo; PID reutilizado com outro instante é outra instância.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstanceId {
    pub exe_path: String,
    pub pid: u32,
    pub started_at_utc_ns: u64,
}

impl InstanceId {
    pub fn new(exe_path: impl AsRef<str>, pid: u32, started_at_utc_ns: u64) -> Self {
        Self {
            exe_path: normalize_exe_path(exe_path.as_ref()),
            pid,
            started_at_utc_ns,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryPhase {
    /// Intenção gravada antes de chamar o adaptador de vídeo. Por si só não comprova que a troca ocorreu.
    ApplyingIntent,
    /// Modo do perfil aplicado e confirmado por releitura.
    ActiveSession,
    /// Jogo encerrado; restauração pendente de confirmação.
    Restoring,
    /// Jogo encerrado e monitor encontrado em um terceiro modo (diferente do aplicado e do retorno).
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Preservar o terceiro modo atual e encerrar a pendência sem escrever no monitor.
    KeepCurrent,
    /// Restaurar o alvo de retorno salvo, conferindo o resultado antes de limpar a pendência.
    RestoreSavedTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayRecoveryRecord {
    pub revision: u64,
    pub profile_id: String,
    pub instances: Vec<InstanceId>,
    pub monitor: MonitorId,
    pub previous_mode: DisplayMode,
    pub requested_mode: DisplayMode,
    pub return_target: DisplayMode,
    /// Modo persistente original do Windows (`ENUM_REGISTRY_SETTINGS`) salvo antes de sincronizar o Registro.
    pub persistent_return_target: Option<DisplayMode>,
    pub phase: RecoveryPhase,
    pub observed_conflict_mode: Option<DisplayMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalError {
    Io(String),
    Corrupted(String),
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "falha de E/S no diário: {msg}"),
            Self::Corrupted(msg) => write!(f, "diário de recuperação corrompido: {msg}"),
        }
    }
}

impl std::error::Error for JournalError {}

pub trait JournalStore {
    fn load(&self) -> Result<Option<DisplayRecoveryRecord>, JournalError>;
    fn save(&mut self, record: &DisplayRecoveryRecord) -> Result<(), JournalError>;
    fn clear(&mut self) -> Result<(), JournalError>;
}

/// Implementação atômica em disco com rotação de backup `.bak`.
pub struct FileJournalStore {
    primary: PathBuf,
    backup: PathBuf,
}

impl FileJournalStore {
    pub fn new(primary: impl Into<PathBuf>) -> Self {
        let primary = primary.into();
        let backup = primary.with_extension("journal.bak");
        Self { primary, backup }
    }

    fn parse_mode(raw: &str) -> Result<DisplayMode, JournalError> {
        let parts: Vec<&str> = raw.split(',').collect();
        if parts.len() != 3 {
            return Err(JournalError::Corrupted(format!("modo inválido: {raw}")));
        }
        let width = parts[0]
            .parse()
            .map_err(|_| JournalError::Corrupted("largura inválida".into()))?;
        let height = parts[1]
            .parse()
            .map_err(|_| JournalError::Corrupted("altura inválida".into()))?;
        let hz = parts[2]
            .parse()
            .map_err(|_| JournalError::Corrupted("frequência inválida".into()))?;
        Ok(DisplayMode::new(width, height, hz))
    }

    fn serialize(record: &DisplayRecoveryRecord) -> String {
        let phase = match record.phase {
            RecoveryPhase::ApplyingIntent => "applying_intent",
            RecoveryPhase::ActiveSession => "active_session",
            RecoveryPhase::Restoring => "restoring",
            RecoveryPhase::Conflict => "conflict",
        };
        let mut out = String::new();
        out.push_str("version=1\n");
        out.push_str(&format!("revision={}\n", record.revision));
        out.push_str(&format!("profile_id={}\n", record.profile_id));
        out.push_str(&format!("monitor={}\n", record.monitor.as_str()));
        out.push_str(&format!(
            "previous={},{},{}\n",
            record.previous_mode.width, record.previous_mode.height, record.previous_mode.hz
        ));
        out.push_str(&format!(
            "requested={},{},{}\n",
            record.requested_mode.width, record.requested_mode.height, record.requested_mode.hz
        ));
        out.push_str(&format!(
            "return_target={},{},{}\n",
            record.return_target.width, record.return_target.height, record.return_target.hz
        ));
        if let Some(persistent) = record.persistent_return_target {
            out.push_str(&format!(
                "persistent_return={},{},{}\n",
                persistent.width, persistent.height, persistent.hz
            ));
        }
        out.push_str(&format!("phase={phase}\n"));
        if let Some(conflict) = record.observed_conflict_mode {
            out.push_str(&format!(
                "conflict_mode={},{},{}\n",
                conflict.width, conflict.height, conflict.hz
            ));
        }
        for inst in &record.instances {
            out.push_str(&format!(
                "instance={}|{}|{}\n",
                inst.pid, inst.started_at_utc_ns, inst.exe_path
            ));
        }
        out
    }

    fn deserialize(raw: &str) -> Result<DisplayRecoveryRecord, JournalError> {
        let mut version_ok = false;
        let mut revision = None;
        let mut profile_id = None;
        let mut monitor = None;
        let mut previous = None;
        let mut requested = None;
        let mut return_target = None;
        let mut persistent_return = None;
        let mut phase = None;
        let mut conflict_mode = None;
        let mut instances = Vec::new();

        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err(JournalError::Corrupted("linha malformada".into()));
            };
            match k {
                "version" if v == "1" => version_ok = true,
                "revision" => {
                    revision = Some(
                        v.parse()
                            .map_err(|_| JournalError::Corrupted("revisão inválida".into()))?,
                    )
                }
                "profile_id" => profile_id = Some(v.to_string()),
                "monitor" => monitor = Some(MonitorId::new(v)),
                "previous" => previous = Some(Self::parse_mode(v)?),
                "requested" => requested = Some(Self::parse_mode(v)?),
                "return_target" => return_target = Some(Self::parse_mode(v)?),
                "persistent_return" => persistent_return = Some(Self::parse_mode(v)?),
                "phase" => {
                    phase = Some(match v {
                        "applying_intent" => RecoveryPhase::ApplyingIntent,
                        "active_session" => RecoveryPhase::ActiveSession,
                        "restoring" => RecoveryPhase::Restoring,
                        "conflict" => RecoveryPhase::Conflict,
                        _ => return Err(JournalError::Corrupted(format!("fase inválida: {v}"))),
                    })
                }
                "conflict_mode" => conflict_mode = Some(Self::parse_mode(v)?),
                "instance" => {
                    let mut parts = v.splitn(3, '|');
                    let pid: u32 = parts
                        .next()
                        .ok_or_else(|| JournalError::Corrupted("pid ausente".into()))?
                        .parse()
                        .map_err(|_| JournalError::Corrupted("pid inválido".into()))?;
                    let started: u64 = parts
                        .next()
                        .ok_or_else(|| JournalError::Corrupted("instante ausente".into()))?
                        .parse()
                        .map_err(|_| JournalError::Corrupted("instante inválido".into()))?;
                    let path = parts
                        .next()
                        .ok_or_else(|| JournalError::Corrupted("caminho ausente".into()))?;
                    instances.push(InstanceId::new(path, pid, started));
                }
                _ => return Err(JournalError::Corrupted(format!("campo desconhecido: {k}"))),
            }
        }

        if !version_ok {
            return Err(JournalError::Corrupted("versão ausente ou incompatível".into()));
        }

        Ok(DisplayRecoveryRecord {
            revision: revision.ok_or_else(|| JournalError::Corrupted("revision ausente".into()))?,
            profile_id: profile_id
                .ok_or_else(|| JournalError::Corrupted("profile_id ausente".into()))?,
            instances,
            monitor: monitor.ok_or_else(|| JournalError::Corrupted("monitor ausente".into()))?,
            previous_mode: previous
                .ok_or_else(|| JournalError::Corrupted("previous ausente".into()))?,
            requested_mode: requested
                .ok_or_else(|| JournalError::Corrupted("requested ausente".into()))?,
            return_target: return_target
                .ok_or_else(|| JournalError::Corrupted("return_target ausente".into()))?,
            persistent_return_target: persistent_return,
            phase: phase.ok_or_else(|| JournalError::Corrupted("phase ausente".into()))?,
            observed_conflict_mode: conflict_mode,
        })
    }

    fn read_path(path: &PathBuf) -> Result<Option<DisplayRecoveryRecord>, JournalError> {
        match fs::read_to_string(path) {
            Ok(content) => Self::deserialize(&content).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(JournalError::Io(e.to_string())),
        }
    }
}

impl JournalStore for FileJournalStore {
    fn load(&self) -> Result<Option<DisplayRecoveryRecord>, JournalError> {
        match Self::read_path(&self.primary) {
            Ok(Some(rec)) => Ok(Some(rec)),
            Ok(None) => Self::read_path(&self.backup),
            Err(primary_err) => match Self::read_path(&self.backup) {
                Ok(Some(bak)) => Ok(Some(bak)),
                Ok(None) => Err(primary_err),
                Err(_) => Err(primary_err),
            },
        }
    }

    fn save(&mut self, record: &DisplayRecoveryRecord) -> Result<(), JournalError> {
        if let Some(parent) = self.primary.parent() {
            fs::create_dir_all(parent).map_err(|e| JournalError::Io(e.to_string()))?;
        }
        // Preserva o último primário válido em `.bak` antes de substituir.
        if Self::read_path(&self.primary).ok().flatten().is_some() {
            let _ = fs::copy(&self.primary, &self.backup);
        }
        let tmp = self
            .primary
            .with_extension(format!("{}.tmp", std::process::id()));
        let payload = Self::serialize(record);
        let mut file = fs::File::create(&tmp).map_err(|e| JournalError::Io(e.to_string()))?;
        file.write_all(payload.as_bytes())
            .and_then(|_| file.sync_data())
            .map_err(|e| {
                let _ = fs::remove_file(&tmp);
                JournalError::Io(e.to_string())
            })?;
        drop(file);
        fs::rename(&tmp, &self.primary).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            JournalError::Io(e.to_string())
        })?;
        Ok(())
    }

    fn clear(&mut self) -> Result<(), JournalError> {
        for path in [&self.primary, &self.backup] {
            if let Err(e) = fs::remove_file(path)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(JournalError::Io(e.to_string()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_journal(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "coreshift-core-journal-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir.join("recovery.journal")
    }

    #[test]
    fn corrupt_primary_falls_back_to_valid_backup_and_both_corrupt_blocks() {
        let path = temp_journal("fallback");
        let mut store = FileJournalStore::new(&path);
        let rec = DisplayRecoveryRecord {
            revision: 1,
            profile_id: "cs2".into(),
            instances: vec![InstanceId::new(r"C:\Games\cs2.exe", 100, 999)],
            monitor: MonitorId::new("DISPLAY1"),
            previous_mode: DisplayMode::new(2560, 1440, 200),
            requested_mode: DisplayMode::new(1920, 1440, 200),
            return_target: DisplayMode::new(2560, 1440, 200),
            persistent_return_target: Some(DisplayMode::new(2560, 1440, 200)),
            phase: RecoveryPhase::ActiveSession,
            observed_conflict_mode: None,
        };
        store.save(&rec).unwrap();
        let mut rec2 = rec.clone();
        rec2.revision = 2;
        store.save(&rec2).unwrap();

        // Corrompe primário: deve carregar o backup válido (revisão 1).
        fs::write(&path, "corrupted-garbage").unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.revision, 1);

        // Corrompe também o backup: deve retornar erro de corrupção.
        fs::write(path.with_extension("journal.bak"), "bad-backup").unwrap();
        assert!(matches!(store.load(), Err(JournalError::Corrupted(_))));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
