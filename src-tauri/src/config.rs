use ns2_core::{Profile, Target};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::path::PathBuf;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bind {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LS,
    RS,
}
impl Bind {
    fn target(self) -> Target {
        match self {
            Self::A => Target::A,
            Self::B => Target::B,
            Self::X => Target::X,
            Self::Y => Target::Y,
            Self::LB => Target::Lb,
            Self::RB => Target::Rb,
            Self::LS => Target::Ls,
            Self::RS => Target::Rs,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Prefs {
    pub enabled: bool,
    pub fast: bool,
    pub tray: bool,
    pub by_letter: bool,
    pub deadzone: u8,
    pub extra: [Option<Bind>; 3],
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            enabled: true,
            fast: false,
            tray: true,
            by_letter: false,
            deadzone: 8,
            extra: [None; 3],
        }
    }
}
impl Prefs {
    pub fn profile(&self) -> Profile {
        Profile {
            by_letter: self.by_letter,
            deadzone: self.deadzone,
            extra: self.extra.map(|x| x.map(Bind::target)),
            ..Profile::default()
        }
    }
    pub fn mapping_changed(&self, next: &Self) -> bool {
        self.by_letter != next.by_letter
            || self.deadzone != next.deadzone
            || self.extra != next.extra
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    output: Output,
    profiles: Profiles,
    fast: bool,
    tray: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    kind: String,
    enabled: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profiles {
    xbox360: Mapping,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Mapping {
    by_letter: bool,
    deadzone: u8,
    extra: [Option<Bind>; 3],
}

pub fn load(path: &Path) -> (Prefs, bool) {
    let unavailable = || {
        (
            Prefs {
                enabled: false,
                ..Prefs::default()
            },
            true,
        )
    };
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Prefs::default(), false),
        Err(_) => return unavailable(),
    };
    let Ok(saved) = serde_json::from_slice::<Stored>(&bytes) else {
        return unavailable();
    };
    let p = saved.profiles.xbox360;
    if saved.version != 1 || saved.output.kind != "xbox360" || p.deadzone > 30 {
        return unavailable();
    }
    (
        Prefs {
            enabled: saved.output.enabled,
            fast: saved.fast,
            tray: saved.tray,
            by_letter: p.by_letter,
            deadzone: p.deadzone,
            extra: p.extra,
        },
        false,
    )
}

pub fn write(path: &Path, p: &Prefs) -> io::Result<()> {
    if p.deadzone > 30 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let value = Stored {
        version: 1,
        output: Output {
            kind: "xbox360".into(),
            enabled: p.enabled,
        },
        profiles: Profiles {
            xbox360: Mapping {
                by_letter: p.by_letter,
                deadzone: p.deadzone,
                extra: p.extra,
            },
        },
        fast: p.fast,
        tray: p.tray,
    };
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec_pretty(&value)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("ns2-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        path.join("prefs.json")
    }
    #[test]
    fn stored_profile_and_preference_are_distinct() {
        let path = root("store");
        let mut prefs = Prefs {
            enabled: false,
            fast: true,
            extra: [Some(Bind::RS), None, None],
            ..Prefs::default()
        };
        write(&path, &prefs).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["output"]["kind"], "xbox360");
        assert_eq!(v["profiles"]["xbox360"]["deadzone"], 8);
        assert_eq!(load(&path).0, prefs);
        prefs.deadzone = 30;
        write(&path, &prefs).unwrap();
        prefs.deadzone = 31;
        assert!(write(&path, &prefs).is_err());
        assert_eq!(load(&path).0.deadzone, 30);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn future_or_corrupt_config_is_preserved() {
        let path = root("future");
        write(&path, &Prefs::default()).unwrap();
        let source = std::fs::read_to_string(&path).unwrap();
        for bad in [
            source.replacen("xbox360", "other", 1),
            source.replace("\"version\": 1", "\"version\": 7"),
            "{".to_owned(),
        ] {
            std::fs::write(&path, &bad).unwrap();
            let (prefs, locked) = load(&path);
            assert!(locked && !prefs.enabled);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        }
        std::fs::remove_file(path).unwrap();
    }
}
