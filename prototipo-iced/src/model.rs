pub type Label = &'static str;
#[cfg(test)]
mod tests;
pub const MODES: &[Label] = &[
    "2560 × 1440",
    "1920 × 1440",
    "1920 × 1080",
    "1440 × 1080",
    "1280 × 960",
];
pub const RATES: &[Label] = &["200 Hz", "165 Hz", "144 Hz", "120 Hz", "60 Hz"];
pub const MONITORS: &[Label] = &["Monitor principal", "Monitor secundário"];
pub const RETURNS: &[Label] = &[
    "Restaurar modo anterior",
    "2560 × 1440 · 200 Hz",
    "1920 × 1080 · 144 Hz",
];
pub const SCALING_DEFAULT: Label = "Padrão do driver";
pub const SCALINGS: &[Label] = &[SCALING_DEFAULT, "Esticado (Tela cheia)", "Centralizado"];
pub const PRIORITIES: &[Label] = &["Manter", "Baixa", "Normal", "Acima do normal", "Alta"];
pub const ENERGY: &[Label] = &["Manter", "Equilibrado", "Alto desempenho"];
pub const DNS: &[Label] = &["Automático", "Cloudflare", "Google", "Quad9"];
pub const SYSTEM_COUNT: usize = 18;
pub const SYSTEM_TABS: &[Label] = &["Jogos", "Interface", "Sugestões", "Privacidade"];
/// (aba_categoria, título, descrição) na mesma ordem de `engine::SYSTEM_IDS`.
pub const SYSTEM_ITEMS: &[(usize, Label, Label)] = &[
    // 0: Jogos (3)
    (0, "Modo de jogo", "Prioriza os recursos do sistema para o jogo ativo."),
    (0, "Otimizações para jogos em janela", "Reduz latência e habilita Flip Model em jogos em janela ou sem bordas."),
    (0, "Gravação em segundo plano", "Registra continuamente os últimos momentos da partida (GameDVR)."),
    // 1: Interface (3)
    (1, "Efeitos de menus e controles", "Exibe efeitos visuais ao abrir menus e caixas do Windows."),
    (1, "Efeitos de transparência", "Usa transparência acrílica/Mica nas superfícies do sistema."),
    (1, "Animações da interface", "Anima as transições de janelas e controles internos."),
    // 2: Sugestões (8)
    (2, "Ofertas personalizadas", "Permite dicas e recomendações baseadas em dados de diagnóstico."),
    (2, "Identificador de publicidade", "Permite que aplicativos usem o ID de publicidade do Windows."),
    (2, "Conteúdo sugerido nas Configurações", "Exibe recomendações no aplicativo Configurações do Windows."),
    (2, "Sugestões nas notificações", "Permite que o sistema exiba dicas de uso nas notificações."),
    (2, "Dicas na tela de bloqueio", "Mostra curiosidades e sugestões na tela de bloqueio."),
    (2, "Dicas e sugestões do Windows", "Exibe recomendações durante o uso normal do sistema."),
    (2, "Experiência de boas-vindas", "Mostra novidades do Windows após atualizações."),
    (2, "Lembretes de configuração", "Sugere concluir a configuração da conta Microsoft ao iniciar."),
    // 3: Privacidade (4)
    (3, "Rastreamento de abertura de apps", "Permite ao menu Iniciar acompanhar os programas mais abertos."),
    (3, "Aprimoramento de escrita", "Envia dados de digitação para melhorar sugestões do teclado."),
    (3, "Personalização de escrita", "Cria dicionário pessoal a partir da sua escrita e digitação."),
    (3, "Reconhecimento de fala online", "Permite reconhecimento de voz na nuvem da Microsoft."),
];
pub const APPS: &[Label] = &["OBS Studio", "Discord", "Steam", "VLC"];
pub const PAGES: &[(&str, &str)] = &[
    ("pad", "Perfis"),
    ("grid", "Sistema"),
    ("globe", "Redes"),
    ("refresh", "Atualizações"),
    ("settings", "Preferências"),
];
pub const LAYOUTS: &[Label] = &["Padrão", "Compacto"];
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    Gray,
    Blue,
    #[default]
    Iris,
    Violet,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    Monitor,
    Mode,
    Rate,
    Scaling,
    Return,
    Cpu,
    Gpu,
    Energy,
    Layout,
    Dns,
}
#[derive(Debug, Clone)]
pub enum Msg {
    HardwareChanged,
    SetAccent(Accent),
    Animations(bool),
    Tooltips(bool),
    TrayOnClose(bool),
    Autostart(bool),
    ResolveConflict(bool),
    Tick,
    TestDisplay,
    PickExeFile,
    NetworkInfoLoaded(String, String),
    DnsMeasured(Vec<coreshift_core::network::BenchmarkSample>),
    DnsApplied(Result<String, String>),
    RefreshWinget,
    WingetLoaded(Result<coreshift_core::updates::WingetInventory, String>),
    UpgradeWinget(String),
    WingetUpgradeFinished(Result<String, String>),
    OpenLogsFolder,
    WindowOpened(iced::window::Id),
    WindowResized(iced::window::Id),
    WindowStyled(u64),
    WindowDrag,
    WindowResize(iced::window::Direction),
    WindowMinimize,
    WindowToggleMaximize,
    WindowMaximized(bool),
    WindowSystemMenu,
    WindowCloseRequest,
    WindowClose(iced::window::Id),
    Tray(crate::tray::Event),
    #[cfg(feature = "preview")]
    Paint(iced::window::Id, u64),
    #[cfg(feature = "preview")]
    Capture(iced::window::Id),
    Nav(usize),
    Pick(usize),
    Search(String),
    Menu,
    Choose,
    ToggleSidebar,
    Tab(bool),
    Monitor(bool),
    Set(Field, Label),
    Switch(bool),
    PersistAltTab(bool),
    Key(bool),
    Play,
    Another,
    CloseOne,
    Finish,
    Focus,
    Edit(bool),
    Cancel,
    Save,
    Remove,
    ConfirmRemove,
    Name(String),
    Exe(String),
    Option(usize, bool),
    SystemTab(usize),
    SetDvrService(bool),
    SetWinGDisabled(bool),
    RemoveGameBar,
    OpenGameBarStore,
    ApplyDns,
    Measure,
    Update(usize),
    Reset,
    RestoreSystem,
    RestoreDns,
}
#[derive(Clone)]
pub struct Profile {
    pub name: String,
    pub exe: String,
    pub screen: Label,
    pub mode: Label,
    pub rate: Label,
    pub scaling: Label,
    pub back: Label,
    pub cpu: Label,
    pub gpu: Label,
    pub energy: Label,
    pub resolution: bool,
    pub persist_alt_tab: bool,
    pub block: bool,
}
impl Profile {
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self.exe.to_lowercase().contains(query)
    }
    fn new(name: &str, exe: &str, i: usize) -> Self {
        Self {
            name: name.into(),
            exe: exe.into(),
            screen: MONITORS[0],
            mode: MODES[(i + 1) % 5],
            rate: RATES[i % 5],
            scaling: SCALING_DEFAULT,
            back: RETURNS[0],
            cpu: PRIORITIES[4],
            gpu: PRIORITIES[3],
            energy: ENERGY[0],
            resolution: true,
            persist_alt_tab: false,
            block: i % 2 == 0,
        }
    }
}
pub struct Session {
    pub index: usize,
    pub profile: Profile,
    pub count: u8,
    pub focused: bool,
    pub original: String,
}
pub struct Form {
    pub new: bool,
    pub name: String,
    pub exe: String,
    pub error: Label,
    pub confirm: bool,
}
impl Form {
    pub fn name_invalid(&self) -> bool {
        let name = self.name.trim();
        name.is_empty() || name.chars().count() > 26
    }
}
pub struct Demo {
    pub appearance: crate::appearance::Appearance,
    pub page: usize,
    pub profiles: Vec<Profile>,
    pub current: usize,
    pub search: String,
    pub chooser: bool,
    pub menu: bool,
    pub sidebar_collapsed: bool,
    pub maximized: bool,
    pub listening: bool,
    pub autostart: bool,
    pub desktop: [String; 2],
    pub session: Option<Session>,
    pub note: String,
    pub form: Option<Form>,
    pub system: [Option<bool>; SYSTEM_COUNT],
    pub system_tab: usize,
    pub dns: Label,
    pub draft: Label,
    pub tested: bool,
    pub updates: [bool; 4],
}
impl Default for Demo {
    fn default() -> Self {
        let profiles = [
            ("Counter-Strike 2", "cs2.exe"),
            ("VALORANT", "VALORANT.exe"),
            ("Minecraft", "javaw.exe"),
            ("Forza Horizon 5", "ForzaHorizon5.exe"),
            ("Cyberpunk 2077", "Cyberpunk2077.exe"),
        ]
        .iter()
        .enumerate()
        .map(|(i, (n, e))| Profile::new(n, e, i))
        .collect();
        Self {
            appearance: Default::default(),
            page: 0,
            profiles,
            current: 0,
            search: String::new(),
            chooser: false,
            menu: false,
            sidebar_collapsed: false,
            maximized: false,
            listening: true,
            autostart: false,
            desktop: ["2560 × 1440 · 200 Hz".into(), "1920 × 1080 · 144 Hz".into()],
            session: None,
            note: String::new(),
            form: None,
            system: [
                Some(true),
                None,
                Some(false),
                Some(true),
                Some(true),
                Some(true),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(true),
                Some(false),
                Some(false),
                Some(false),
            ],
            system_tab: 0,
            dns: DNS[0],
            draft: DNS[0],
            tested: false,
            updates: [false; 4],
        }
    }
}
impl Demo {
    pub fn active(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.index == self.current)
    }
    pub fn display(&self) -> String {
        if let Some(s) = &self.session {
            if s.profile.resolution {
                return format!("{} · {}", s.profile.mode, s.profile.rate);
            }
            return s.original.clone();
        }
        self.desktop[usize::from(
            self.profiles
                .get(self.current)
                .is_some_and(|p| p.screen == MONITORS[1]),
        )]
        .clone()
    }
    fn finish(&mut self) {
        if let Some(s) = self.session.take() {
            let monitor = usize::from(s.profile.screen == MONITORS[1]);
            if s.profile.resolution && s.profile.back != RETURNS[0] {
                self.desktop[monitor] = s.profile.back.into();
            }
            self.note = "Desktop restaurado".into();
        }
    }
    pub fn change(&mut self, msg: Msg) {
        use Msg::*;
        match msg {
            SetAccent(tint) => self.appearance.accent = tint,
            HardwareChanged => {}
            Animations(enabled) => self.appearance.animate = enabled,
            Tooltips(enabled) => self.appearance.tips = enabled,
            TrayOnClose(enabled) => self.appearance.tray_on_close = enabled,
            Autostart(enabled) => self.autostart = enabled,
            SystemTab(tab) => {
                self.system_tab = tab.min(SYSTEM_TABS.len().saturating_sub(1));
                self.note.clear();
            }
            SetDvrService(_) | SetWinGDisabled(_) | RemoveGameBar | OpenGameBarStore => (),
            ResolveConflict(_)
            | Tick
            | TestDisplay
            | PickExeFile
            | NetworkInfoLoaded(..)
            | DnsMeasured(_)
            | DnsApplied(_)
            | RefreshWinget
            | WingetLoaded(_)
            | UpgradeWinget(_)
            | WingetUpgradeFinished(_)
            | OpenLogsFolder
            | WindowOpened(_)
            | WindowResized(_)
            | WindowStyled(_)
            | WindowDrag
            | WindowResize(_)
            | WindowMinimize
            | WindowToggleMaximize
            | WindowMaximized(_)
            | WindowSystemMenu
            | WindowCloseRequest
            | WindowClose(_)
            | Tray(_) => (),
            #[cfg(feature = "preview")]
            Paint(..) | Capture(..) => (),
            Nav(i) => {
                self.page = i;
                self.menu = false;
                self.chooser = false;
                self.note.clear();
                self.form = None
            }
            Menu => self.menu = !self.menu,
            ToggleSidebar => self.sidebar_collapsed = !self.sidebar_collapsed,
            Choose => {
                self.search.clear();
                self.chooser = !self.chooser;
                self.menu = false;
                self.note.clear()
            }
            Tab(_) => {}
            Pick(i) => {
                self.current = i;
                self.chooser = false;
                self.note.clear()
            }
            Search(s) => self.search = s,
            Monitor(v) => {
                self.listening = v;
                if !v { self.finish() } else { self.note.clear() }
            }
            Set(Field::Layout, x) => {
                self.appearance.layout = x;
                self.note = "Densidade atualizada".into()
            }
            Set(Field::Dns, x) => {
                self.draft = x;
                self.note.clear()
            }
            Set(..) | Switch(_) | PersistAltTab(_) | Key(_) => {
                let p = &mut self.profiles[self.current];
                match msg {
                    Set(Field::Monitor, x) => p.screen = x,
                    Set(Field::Mode, x) => p.mode = x,
                    Set(Field::Rate, x) => p.rate = x,
                    Set(Field::Scaling, x) => p.scaling = x,
                    Set(Field::Return, x) => p.back = x,
                    Set(Field::Cpu, x) => p.cpu = x,
                    Set(Field::Gpu, x) => p.gpu = x,
                    Set(Field::Energy, x) => p.energy = x,
                    Switch(v) => p.resolution = v,
                    PersistAltTab(v) => p.persist_alt_tab = v,
                    Key(v) => p.block = v,
                    _ => (),
                }
                self.note = if self.active() {
                    "Vale na próxima partida"
                } else {
                    "Perfil atualizado"
                }
                .into();
            }
            Play if self.listening && self.session.is_none() && !self.profiles.is_empty() => {
                self.session = Some(Session {
                    index: self.current,
                    profile: self.profiles[self.current].clone(),
                    count: 1,
                    focused: true,
                    original: self.display(),
                });
                self.note.clear();
            }
            Play => {}
            Another => {
                if let Some(s) = &mut self.session {
                    s.count = (s.count + 1).min(2)
                }
            }
            Focus => {
                if let Some(s) = &mut self.session {
                    s.focused = !s.focused
                }
            }
            CloseOne => {
                if self.session.as_ref().is_some_and(|s| s.count == 2) {
                    self.session.as_mut().unwrap().count = 1
                } else {
                    self.finish()
                }
            }
            Finish => self.finish(),
            Edit(new) => {
                self.chooser = false;
                let (name, exe) = if new {
                    (String::new(), String::new())
                } else {
                    let p = &self.profiles[self.current];
                    (p.name.clone(), p.exe.clone())
                };
                self.form = Some(Form {
                    new,
                    name,
                    exe,
                    error: "",
                    confirm: false,
                });
            }
            Cancel if self.menu => self.menu = false,
            Cancel if self.form.as_ref().is_some_and(|f| f.confirm) => {
                self.form.as_mut().unwrap().confirm = false
            }
            Cancel => {
                self.form = None;
                self.chooser = false;
                self.search.clear()
            }
            Name(v) => {
                if let Some(f) = &mut self.form {
                    f.name = v;
                    f.error = ""
                }
            }
            Exe(v) => {
                if let Some(f) = &mut self.form {
                    f.exe = v;
                    f.error = ""
                }
            }
            Save => {
                let Some(f) = self.form.as_mut() else { return };
                let (name, exe) = (f.name.trim(), f.exe.trim());
                if name.is_empty() {
                    f.error = "Digite o nome do jogo.";
                    return;
                }
                if name.chars().count() > 26 {
                    f.error = "Use até 26 caracteres no nome do jogo.";
                    return;
                }
                let has_path_sep = exe.contains('\\') || exe.contains('/');
                let max_exe_len = if has_path_sep { 260 } else { 38 };
                if exe.chars().count() > max_exe_len {
                    f.error = if has_path_sep {
                        "Use um caminho de até 260 caracteres no executável."
                    } else {
                        "Use até 38 caracteres no executável."
                    };
                    return;
                }
                if !exe.to_lowercase().ends_with(".exe") || exe.len() <= 4 {
                    f.error = "Informe um executável, como jogo.exe.";
                    return;
                }
                if self
                    .profiles
                    .iter()
                    .enumerate()
                    .any(|(i, p)| (f.new || i != self.current) && p.exe.eq_ignore_ascii_case(exe))
                {
                    f.error = "Esse executável já tem perfil. Escolha outro.";
                    return;
                }
                if f.new {
                    self.current = self.profiles.len();
                    let mut p = Profile::new(name, exe, 5);
                    p.resolution = false;
                    p.block = false;
                    p.cpu = "Manter";
                    p.gpu = "Manter";
                    p.energy = "Manter";
                    self.profiles.push(p);
                } else {
                    let p = &mut self.profiles[self.current];
                    p.name = name.into();
                    p.exe = exe.into();
                }
                self.search.clear();
                self.form = None;
                self.chooser = false;
                self.note = "Perfil salvo na simulação".into();
            }
            Remove => {
                if let Some(f) = &mut self.form {
                    f.confirm = true
                }
            }
            ConfirmRemove => {
                if self.active() {
                    self.finish()
                }
                if let Some(s) = &mut self.session {
                    if s.index > self.current {
                        s.index -= 1
                    }
                }
                self.profiles.remove(self.current);
                self.current = 0;
                self.chooser = false;
                self.form = None;
                self.search.clear();
                self.note = "Perfil removido".into();
                if self.profiles.is_empty() {
                    self.listening = false
                }
            }
            Option(i, x) => {
                self.system[i] = Some(x);
                self.note = "Ajuste simulado".into()
            }
            RestoreSystem => {
                self.system = Self::default().system;
                self.note = "Ajustes restaurados".into()
            }
            Measure => {
                self.tested = true;
                self.note = "Medição simulada concluída".into()
            }
            ApplyDns => {
                self.dns = self.draft;
                self.note = "DNS atualizado na simulação".into()
            }
            RestoreDns => {
                self.dns = DNS[0];
                self.draft = DNS[0];
                self.note = "DNS restaurado".into()
            }
            Update(i) => {
                if i == 4 {
                    self.updates.fill(true)
                } else {
                    self.updates[i] = true
                }
                self.note = "Atualização simulada".into()
            }
            Reset => {
                *self = Self {
                    appearance: self.appearance,
                    ..Self::default()
                }
            }
        }
    }
}
