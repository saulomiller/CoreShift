//! Gestão de DNS por adaptador/família (IPv4/IPv6), backup pré-escrita e benchmark DNS.
use std::{
    collections::{HashMap, HashSet},
    net::{Ipv4Addr, Ipv6Addr},
};

pub const MAX_DNS_SERVERS: usize = 16;
pub const REQUIRED_BENCHMARK_SAMPLES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressFamily {
    Ipv4,
    Ipv6,
}

impl AddressFamily {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ipv4 => "IPv4",
            Self::Ipv6 => "IPv6",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsConfig {
    Automatic,
    Manual(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsError {
    InvalidAddress(String),
    TooManyServers(usize),
    EmptyManualList,
    ElevationDenied,
    ApplyFailed(String),
    NoBackup,
}

impl DnsConfig {
    pub fn validate(&self, family: AddressFamily) -> Result<Self, DnsError> {
        match self {
            Self::Automatic => Ok(Self::Automatic),
            Self::Manual(list) => {
                if list.is_empty() {
                    return Err(DnsError::EmptyManualList);
                }
                if list.len() > MAX_DNS_SERVERS {
                    return Err(DnsError::TooManyServers(list.len()));
                }
                let mut seen = HashSet::new();
                let mut clean = Vec::with_capacity(list.len());
                for raw in list {
                    let s = raw.trim();
                    let valid = match family {
                        AddressFamily::Ipv4 => s.parse::<Ipv4Addr>().is_ok(),
                        AddressFamily::Ipv6 => s.parse::<Ipv6Addr>().is_ok(),
                    };
                    if !valid {
                        return Err(DnsError::InvalidAddress(s.to_string()));
                    }
                    let key = s.to_ascii_lowercase();
                    if seen.insert(key) {
                        clean.push(s.to_string());
                    }
                }
                Ok(Self::Manual(clean))
            }
        }
    }
}

pub fn backup_key(adapter_guid: &str, family: AddressFamily) -> String {
    format!("{}|{}", adapter_guid.trim(), family.as_str())
}

pub trait DnsAdapter {
    fn read_dns(&self, adapter_guid: &str, family: AddressFamily) -> Result<DnsConfig, DnsError>;
    fn apply_dns(
        &mut self,
        adapter_guid: &str,
        family: AddressFamily,
        config: &DnsConfig,
    ) -> Result<(), DnsError>;
}

#[derive(Debug, Default)]
pub struct NetworkDnsCoordinator {
    backups: HashMap<String, DnsConfig>,
}

impl NetworkDnsCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_backup(&self, adapter_guid: &str, family: AddressFamily) -> bool {
        self.backups.contains_key(&backup_key(adapter_guid, family))
    }

    /// Aplica DNS validado; dispensa escrita se idêntico e salva backup antes da elevação.
    pub fn apply(
        &mut self,
        adapter_guid: &str,
        family: AddressFamily,
        desired: &DnsConfig,
        adapter: &mut dyn DnsAdapter,
    ) -> Result<bool, DnsError> {
        let validated = desired.validate(family)?;
        let current = adapter.read_dns(adapter_guid, family)?;
        if current == validated {
            return Ok(false);
        }
        let key = backup_key(adapter_guid, family);
        let had_backup = self.backups.contains_key(&key);
        if !had_backup {
            self.backups.insert(key.clone(), current);
        }
        if let Err(err) = adapter.apply_dns(adapter_guid, family, &validated) {
            if !had_backup {
                self.backups.remove(&key);
            }
            return Err(err);
        }
        let confirmed = adapter.read_dns(adapter_guid, family)?;
        if confirmed != validated {
            return Err(DnsError::ApplyFailed("DNS não confirmado após escrita".into()));
        }
        Ok(true)
    }

    /// Restaura o backup salvo e só o consome após confirmação pós-escrita.
    pub fn restore(
        &mut self,
        adapter_guid: &str,
        family: AddressFamily,
        adapter: &mut dyn DnsAdapter,
    ) -> Result<(), DnsError> {
        let key = backup_key(adapter_guid, family);
        let original = self.backups.get(&key).cloned().ok_or(DnsError::NoBackup)?;
        adapter.apply_dns(adapter_guid, family, &original)?;
        let confirmed = adapter.read_dns(adapter_guid, family)?;
        if confirmed != original {
            return Err(DnsError::ApplyFailed(
                "restauração de DNS não confirmada".into(),
            ));
        }
        self.backups.remove(&key);
        Ok(())
    }
}

/// Constrói pacote DNS UDP (RFC 1035, consulta tipo A, classe IN) sem dependências externas.
pub fn build_dns_query_packet(domain: &str, tx_id: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // RD = 1
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT = 1
    pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in domain.trim_matches('.').split('.') {
        let bytes = label.as_bytes();
        pkt.push(bytes.len().min(63) as u8);
        pkt.extend_from_slice(&bytes[..bytes.len().min(63)]);
    }
    pkt.push(0); // fim do QNAME
    pkt.extend_from_slice(&[0x00, 0x01]); // QTYPE = A
    pkt.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN
    pkt
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkSample {
    pub server: String,
    pub latencies_ms: Vec<u32>,
}

impl BenchmarkSample {
    pub fn is_eligible_for_fastest(&self) -> bool {
        self.latencies_ms.len() >= REQUIRED_BENCHMARK_SAMPLES
    }

    pub fn median_ms(&self) -> Option<u32> {
        if self.latencies_ms.is_empty() {
            return None;
        }
        let mut sorted = self.latencies_ms.clone();
        sorted.sort_unstable();
        Some(sorted[sorted.len() / 2])
    }
}

/// Escolhe o servidor mais rápido apenas entre candidatos com 5 respostas válidas.
pub fn pick_fastest_server(samples: &[BenchmarkSample]) -> Option<(&str, u32)> {
    samples
        .iter()
        .filter(|s| s.is_eligible_for_fastest())
        .filter_map(|s| s.median_ms().map(|m| (s.server.as_str(), m)))
        .min_by_key(|(_, median)| *median)
}
