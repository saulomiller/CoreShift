//! Validação, normalização e snapshots imutáveis de perfis de jogos.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MonitorId(pub String);

impl MonitorId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into().trim().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MonitorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

impl DisplayMode {
    pub const fn new(width: u32, height: u32, hz: u32) -> Self {
        Self { width, height, hz }
    }

    pub fn validate(self) -> Result<(), ProfileError> {
        // Cobre super-ultrawide 32:9, 8K e Eyefinity; sem teto de Hz (60 a 540+ Hz).
        if !(640..=15360).contains(&self.width)
            || !(480..=8640).contains(&self.height)
            || self.hz < 30
        {
            return Err(ProfileError::InvalidDisplayMode(self));
        }
        Ok(())
    }
}

impl fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}@{}Hz", self.width, self.height, self.hz)
    }
}

/// Monitor conectado à área de trabalho, enumerado pela camada nativa (sem dependência de SO aqui).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Nome GDI real da saída (ex.: `\\.\DISPLAY1`).
    pub id: MonitorId,
    /// Nome amigável do monitor; vazio quando genérico ("Generic PnP Monitor").
    pub friendly_name: String,
    /// `true` quando é o monitor principal do Windows.
    pub is_primary: bool,
    /// Modo ativo atual (`ENUM_CURRENT_SETTINGS`).
    pub active_mode: DisplayMode,
    /// Modo persistente de logon (`ENUM_REGISTRY_SETTINGS`), se legível.
    pub persistent_mode: Option<DisplayMode>,
    /// Modos suportados reportados pelo driver (>= 640x480, >= 30 Hz).
    pub supported_modes: Vec<DisplayMode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScalingMode {
    /// Usa o padrão atual do driver/monitor sem forçar `DM_DISPLAYFIXEDOUTPUT`.
    #[default]
    DriverDefault,
    /// Força tela cheia esticada (`DMDFO_STRETCH = 1`), ideal para 4:3 esticado (ex.: CS2).
    Stretched,
    /// Força imagem centralizada sem esticar (`DMDFO_CENTER = 2`).
    Centered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnPolicy {
    Automatic,
    Explicit(DisplayMode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSettings {
    pub enabled: bool,
    pub monitor: MonitorId,
    pub target_mode: DisplayMode,
    pub scaling: ScalingMode,
    /// Quando `true`, sincroniza também o modo persistente (`CDS_UPDATEREGISTRY`) durante a partida
    /// e restaura o modo persistente original ao encerrar/recuperar (evita troca dupla no Alt+Tab em SDL3/DXGI).
    pub persist_during_session: bool,
    pub return_policy: ReturnPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub process_name: String,
    pub video: VideoSettings,
}

/// Cópia imutável do perfil capturada no início de uma sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSnapshot {
    pub id: String,
    pub name: String,
    pub normalized_exe_path: String,
    pub process_name: String,
    pub video: VideoSettings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    EmptyName,
    EmptyExecutablePath,
    InvalidDisplayMode(DisplayMode),
    DuplicateExecutablePath(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => f.write_str("nome do perfil vazio"),
            Self::EmptyExecutablePath => f.write_str("caminho do executável vazio"),
            Self::InvalidDisplayMode(m) => write!(f, "modo de vídeo inválido: {m}"),
            Self::DuplicateExecutablePath(p) => write!(f, "executável já cadastrado: {p}"),
        }
    }
}

impl std::error::Error for ProfileError {}

/// Normaliza caminho de executável para comparação case-insensitive no Windows.
pub fn normalize_exe_path(raw: &str) -> String {
    raw.trim().replace('/', "\\").to_ascii_lowercase()
}

/// Compara executável de perfil com o caminho completo de uma instância viva.
/// Perfis com caminho completo exigem correspondência exata; perfis só com nome (`cs2.exe`)
/// comparam pelo nome do arquivo (compatibilidade com cadastro simplificado/legado).
pub fn matches_executable(profile_normalized_exe: &str, instance_normalized_exe: &str) -> bool {
    if profile_normalized_exe.contains('\\') || profile_normalized_exe.contains(':') {
        profile_normalized_exe == instance_normalized_exe
    } else {
        let inst_file = instance_normalized_exe
            .rsplit('\\')
            .next()
            .unwrap_or(instance_normalized_exe);
        profile_normalized_exe == inst_file
    }
}

/// Extrai o nome do processo preservando pontos internos e removendo apenas `.exe` final.
pub fn extract_process_name(raw_path: &str) -> String {
    let trimmed = raw_path.trim().replace('/', "\\");
    let file = trimmed
        .rsplit('\\')
        .next()
        .unwrap_or("")
        .trim();
    if file.len() >= 4 && file[file.len() - 4..].eq_ignore_ascii_case(".exe") {
        file[..file.len() - 4].to_string()
    } else {
        file.to_string()
    }
}

impl GameProfile {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        exe_path: impl Into<String>,
        video: VideoSettings,
    ) -> Result<Self, ProfileError> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(ProfileError::EmptyName);
        }
        let exe_path = exe_path.into().trim().replace('/', "\\");
        if exe_path.is_empty() {
            return Err(ProfileError::EmptyExecutablePath);
        }
        video.target_mode.validate()?;
        if let ReturnPolicy::Explicit(ret) = video.return_policy {
            ret.validate()?;
        }
        let process_name = extract_process_name(&exe_path);
        if process_name.is_empty() {
            return Err(ProfileError::EmptyExecutablePath);
        }
        Ok(Self {
            id: id.into(),
            name,
            exe_path,
            process_name,
            video,
        })
    }

    pub fn normalized_exe_path(&self) -> String {
        normalize_exe_path(&self.exe_path)
    }

    pub fn snapshot(&self) -> ProfileSnapshot {
        ProfileSnapshot {
            id: self.id.clone(),
            name: self.name.clone(),
            normalized_exe_path: self.normalized_exe_path(),
            process_name: self.process_name.clone(),
            video: self.video.clone(),
        }
    }
}

/// Catálogo validado de perfis, impedindo duplicatas de caminho sem bloquear homônimos em pastas distintas.
#[derive(Debug, Default, Clone)]
pub struct ProfileCatalog {
    profiles: Vec<GameProfile>,
}

impl ProfileCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, profile: GameProfile) -> Result<(), ProfileError> {
        let key = profile.normalized_exe_path();
        if self
            .profiles
            .iter()
            .any(|existing| existing.normalized_exe_path() == key)
        {
            return Err(ProfileError::DuplicateExecutablePath(profile.exe_path));
        }
        self.profiles.push(profile);
        Ok(())
    }

    pub fn update(&mut self, profile: GameProfile) -> Result<(), ProfileError> {
        let key = profile.normalized_exe_path();
        if self
            .profiles
            .iter()
            .any(|existing| existing.id != profile.id && existing.normalized_exe_path() == key)
        {
            return Err(ProfileError::DuplicateExecutablePath(profile.exe_path));
        }
        if let Some(slot) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *slot = profile;
        } else {
            self.profiles.push(profile);
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&GameProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &GameProfile> {
        self.profiles.iter()
    }

    pub fn len(&self) -> usize {
        self.profiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_executable_preserves_internal_dots_and_homonyms_in_different_folders() {
        let video = VideoSettings {
            enabled: true,
            monitor: MonitorId::new("DISPLAY1"),
            target_mode: DisplayMode::new(1920, 1440, 200),
            scaling: ScalingMode::Stretched,
            persist_during_session: false,
            return_policy: ReturnPolicy::Automatic,
        };
        let p1 = GameProfile::new("1", "Jogo A", r"C:\Games\A\app.v2.EXE", video.clone()).unwrap();
        let p2 = GameProfile::new("2", "Jogo B", r"D:\Games\B\app.v2.exe", video.clone()).unwrap();
        let dup = GameProfile::new("3", "Dup", r"c:/games/a/APP.V2.exe", video).unwrap();

        assert_eq!(p1.process_name, "app.v2");
        assert_eq!(p2.process_name, "app.v2");

        let mut catalog = ProfileCatalog::new();
        catalog.add(p1).unwrap();
        catalog.add(p2).unwrap();
        assert!(matches!(
            catalog.add(dup),
            Err(ProfileError::DuplicateExecutablePath(_))
        ));
        assert_eq!(catalog.len(), 2);
    }

    #[test]
    fn validation_accepts_super_ultrawide_8k_and_high_refresh() {
        assert!(DisplayMode::new(5120, 1440, 240).validate().is_ok());
        assert!(DisplayMode::new(7680, 4320, 60).validate().is_ok());
        assert!(DisplayMode::new(11520, 2160, 60).validate().is_ok());
        assert!(DisplayMode::new(1920, 1080, 540).validate().is_ok());
        assert!(DisplayMode::new(15361, 1080, 60).validate().is_err());
        assert!(DisplayMode::new(1920, 1080, 29).validate().is_err());
    }
}
