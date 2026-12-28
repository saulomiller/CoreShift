//! Adaptadores nativos Windows para o CoreShift, com `unsafe` isolado nas fronteiras Win32.
pub mod coexistence;
pub mod display;
pub mod keyboard;
#[cfg(windows)]
mod names;
pub mod power;
pub mod priorities;
pub mod process;
pub mod registry;
pub mod tools;

#[cfg(windows)]
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
