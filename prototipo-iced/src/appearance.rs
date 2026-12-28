use crate::model::{Accent, LAYOUTS, Label};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appearance {
    pub accent: Accent,
    pub layout: Label,
    pub animate: bool,
    pub tips: bool,
    pub tray_on_close: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            accent: Accent::Iris,
            layout: LAYOUTS[0],
            animate: true,
            tips: true,
            tray_on_close: true,
        }
    }
}

pub fn path() -> Option<PathBuf> {
    #[cfg(windows)]
    let dir = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    dir.filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("CoreShift").join("appearance.ini"))
}

impl Appearance {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut prefs = Self::default();
        let file = match fs::File::open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(prefs),
            result => result?,
        };
        let mut data = String::new();
        file.take(4096).read_to_string(&mut data)?;
        for line in data.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("accent", "gray") => prefs.accent = Accent::Gray,
                ("accent", "blue") => prefs.accent = Accent::Blue,
                ("accent", "iris") => prefs.accent = Accent::Iris,
                ("accent", "violet") => prefs.accent = Accent::Violet,
                ("density", "compact") => prefs.layout = LAYOUTS[1],
                ("density", "standard") => prefs.layout = LAYOUTS[0],
                ("animations", v) => prefs.animate = v.parse().unwrap_or(prefs.animate),
                ("tooltips", v) => prefs.tips = v.parse().unwrap_or(prefs.tips),
                ("tray_on_close", v) => {
                    prefs.tray_on_close = v.parse().unwrap_or(prefs.tray_on_close)
                }
                _ => {}
            }
        }
        Ok(prefs)
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        let accent = match self.accent {
            Accent::Gray => "gray",
            Accent::Blue => "blue",
            Accent::Iris => "iris",
            Accent::Violet => "violet",
        };
        let density = if self.layout == LAYOUTS[1] {
            "compact"
        } else {
            "standard"
        };
        let data = format!(
            "accent={accent}\ndensity={density}\nanimations={}\ntooltips={}\ntray_on_close={}\n",
            self.animate, self.tips, self.tray_on_close
        );
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Só substitui a versão anterior após a gravação completa na mesma pasta.
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&tmp)?;
        let written = file
            .write_all(data.as_bytes())
            .and_then(|_| file.sync_data());
        drop(file);
        let result = written.and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dispatch,
        model::{Field, Msg},
        ui::Interface,
    };

    fn isolated(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "coreshift-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        dir.join("appearance.ini")
    }

    #[test]
    fn reopening_restores_only_appearance() {
        let path = isolated("reopen");
        let mut app = Interface::open(Some(path.clone()));
        assert_eq!(app.demo.appearance, Appearance::default());
        let _ = dispatch(&mut app, Msg::Play);
        assert!(!path.exists());
        for message in [
            Msg::SetAccent(Accent::Blue),
            Msg::Set(Field::Layout, LAYOUTS[1]),
            Msg::Animations(false),
            Msg::Tooltips(false),
            Msg::TrayOnClose(false),
        ] {
            let _ = dispatch(&mut app, message);
            let reopened = Interface::open(Some(path.clone()));
            assert_eq!(reopened.demo.appearance, app.demo.appearance);
            assert!(!reopened.demo.active());
        }
        let expected = Appearance {
            accent: Accent::Blue,
            layout: LAYOUTS[1],
            animate: false,
            tips: false,
            tray_on_close: false,
        };
        let _ = dispatch(&mut app, Msg::Reset);
        assert_eq!(app.demo.appearance, expected);
        assert_eq!(Appearance::load(&path).unwrap(), expected);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "accent=blue\ndensity=compact\nanimations=false\ntooltips=false\ntray_on_close=false\n"
        );
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn invalid_fields_keep_defaults_and_valid_fields_load() {
        let path = isolated("invalid");
        fs::write(
            &path,
            "accent=unknown\ndensity=compact\nanimations=???\ntooltips=false\n",
        )
        .unwrap();
        let prefs = Appearance::load(&path).unwrap();
        assert_eq!(
            prefs,
            Appearance {
                layout: LAYOUTS[1],
                tips: false,
                ..Default::default()
            }
        );
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn storage_error_keeps_changes_in_memory_and_reports_them() {
        let mut app = Interface::open(None);
        let _ = dispatch(&mut app, Msg::SetAccent(Accent::Violet));
        assert_eq!(app.demo.appearance.accent, Accent::Violet);
        assert!(app.demo.note.contains("Falha ao salvar"));
    }
}
