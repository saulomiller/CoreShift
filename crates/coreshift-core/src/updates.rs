//! Parser isolado de `winget upgrade` e coordenação de encerramento sem bloquear vídeo/energia.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WingetPackage {
    pub name: String,
    pub id: String,
    pub installed_version: String,
    pub available_version: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WingetInventory {
    Empty,
    Available(Vec<WingetPackage>),
    IncompatibleOutput(String),
}

fn is_truncated(field: &str) -> bool {
    field.ends_with('…') || field.ends_with("...")
}

fn slice_cols(line: &str, start_col: usize, end_col: Option<usize>) -> String {
    let chars: Vec<char> = line.chars().collect();
    if start_col >= chars.len() {
        return String::new();
    }
    let end = end_col.map_or(chars.len(), |e| e.min(chars.len()));
    if end <= start_col {
        return String::new();
    }
    chars[start_col..end].iter().collect::<String>().trim().to_string()
}

fn find_column_start(header: &str, names: &[&str]) -> Option<usize> {
    let lower = header.to_ascii_lowercase();
    for needle in names {
        if let Some(byte_idx) = lower.find(needle) {
            return Some(header[..byte_idx].chars().count());
        }
    }
    None
}

/// Interpreta saída tabular do `winget upgrade` por posições fixas de coluna do cabeçalho,
/// rejeitando IDs truncados ou ambíguos.
pub fn parse_winget_upgrade_output(output: &str) -> WingetInventory {
    let lines: Vec<&str> = output
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .collect();

    if lines.is_empty() {
        return WingetInventory::Empty;
    }

    let lower_all = output.to_ascii_lowercase();
    if lower_all.contains("no installed package found matching input criteria")
        || lower_all.contains("nenhum pacote instalado encontrado")
        || lower_all.contains("no applicable upgrade found")
        || lower_all.contains("nenhuma atualização aplicável")
    {
        return WingetInventory::Empty;
    }

    let Some(sep_idx) = lines
        .iter()
        .position(|l| l.trim().len() >= 10 && l.trim().chars().all(|c| c == '-'))
    else {
        return WingetInventory::IncompatibleOutput("cabeçalho tabular ausente".into());
    };

    if sep_idx == 0 {
        return WingetInventory::IncompatibleOutput("linha de colunas ausente".into());
    }

    let header = lines[sep_idx - 1];
    let Some(id_col) = find_column_start(header, &[" id ", "id"]) else {
        return WingetInventory::IncompatibleOutput("coluna Id não encontrada".into());
    };
    let id_col = if header.chars().nth(id_col) == Some(' ') {
        id_col + 1
    } else {
        id_col
    };
    let Some(ver_col) = find_column_start(header, &["version", "versão", "versao"]) else {
        return WingetInventory::IncompatibleOutput("coluna Version não encontrada".into());
    };
    let Some(avail_col) = find_column_start(header, &["available", "disponível", "disponivel"])
    else {
        return WingetInventory::IncompatibleOutput("coluna Available não encontrada".into());
    };
    let source_col = find_column_start(header, &["source", "origem"]);

    if !(id_col < ver_col && ver_col < avail_col) {
        return WingetInventory::IncompatibleOutput("ordem de colunas inesperada".into());
    }

    let mut packages = Vec::new();
    for line in &lines[sep_idx + 1..] {
        let trimmed = line.trim();
        let trimmed_lower = trimmed.to_ascii_lowercase();
        // Ao encontrar qualquer rodapé/resumo do WinGet ("N upgrades available",
        // "N atualizações disponíveis", "Use --include-unknown...", "Os seguintes pacotes..."),
        // encerra a leitura da tabela.
        let is_footer = trimmed_lower.contains("--include-unknown")
            || trimmed_lower.contains("--include-pinned")
            || trimmed_lower.contains("upgrades available")
            || trimmed_lower.contains("upgrade available")
            || trimmed_lower.contains("atualizações disponíveis")
            || trimmed_lower.contains("atualizacoes disponiveis")
            || trimmed_lower.contains("atualização disponível")
            || trimmed_lower.contains("atualizacao disponivel")
            || trimmed_lower.contains("package(s) have")
            || trimmed_lower.contains("pacote(s)")
            || trimmed_lower.starts_with("os seguintes pacotes")
            || trimmed_lower.starts_with("the following packages")
            || trimmed_lower.starts_with("alguns pacotes")
            || trimmed_lower.starts_with("some packages");
        if is_footer {
            break;
        }
        if line.chars().count() < avail_col {
            continue;
        }

        let mut name = slice_cols(line, 0, Some(id_col));
        let mut id = slice_cols(line, id_col, Some(ver_col));
        let mut installed = slice_cols(line, ver_col, Some(avail_col));
        let mut available = slice_cols(line, avail_col, source_col);
        let mut source = source_col
            .map(|sc| slice_cols(line, sc, None))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "winget".to_string());

        if name.is_empty() || id.is_empty() || available.is_empty() {
            continue;
        }
        // Fallback seguro quando o WinGet desloca colunas por caracteres largos ou ID longo:
        // tenta extrair da direita para a esquerda [source?] [available] [installed] [id] [name].
        if !is_truncated(&id)
            && (id.contains(' ') || installed.contains(' ') || available.contains(' '))
        {
            let tokens: Vec<&str> = trimmed.split_whitespace().collect();
            let has_source = source_col.is_some()
                && tokens.last().is_some_and(|t| {
                    t.eq_ignore_ascii_case("winget") || t.eq_ignore_ascii_case("msstore")
                });
            let tail = if has_source { 4 } else { 3 };
            if tokens.len() > tail {
                let n = tokens.len();
                let (cand_id, cand_inst, cand_avail, cand_src, name_end) = if has_source {
                    (
                        tokens[n - 4],
                        tokens[n - 3],
                        tokens[n - 2],
                        tokens[n - 1],
                        n - 4,
                    )
                } else {
                    (tokens[n - 3], tokens[n - 2], tokens[n - 1], "winget", n - 3)
                };
                if !is_truncated(cand_id)
                    && cand_id.contains('.')
                    && !cand_id.contains(' ')
                    && !cand_avail.is_empty()
                {
                    name = tokens[..name_end].join(" ");
                    id = cand_id.to_string();
                    installed = cand_inst.to_string();
                    available = cand_avail.to_string();
                    source = cand_src.to_string();
                }
            }
        }
        if is_truncated(&id) || id.contains(' ') {
            return WingetInventory::IncompatibleOutput(format!("ID ambíguo ou truncado: {id}"));
        }

        packages.push(WingetPackage {
            name,
            id,
            installed_version: installed,
            available_version: available,
            source,
        });
    }

    if packages.is_empty() {
        WingetInventory::Empty
    } else {
        WingetInventory::Available(packages)
    }
}

/// Garante que o encerramento libera vídeo/teclado/energia imediatamente mesmo se um instalador estiver em curso.
#[derive(Debug, Default)]
pub struct ShutdownCoordinator {
    pub installer_running: bool,
    pub accepting_new_operations: bool,
    pub desktop_released: bool,
    pub installer_killed: bool,
}

impl ShutdownCoordinator {
    pub fn new() -> Self {
        Self {
            installer_running: false,
            accepting_new_operations: true,
            desktop_released: false,
            installer_killed: false,
        }
    }

    pub fn begin_shutdown(&mut self, release_desktop: impl FnOnce()) {
        self.accepting_new_operations = false;
        release_desktop();
        self.desktop_released = true;
        // Nunca mata um instalador em curso; apenas impede novas operações e garante retorno do desktop.
    }
}
