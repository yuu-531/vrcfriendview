use app_core::resources::{DisplayMode, MemoryPolicy, Resource};
use std::{fs, io, num::NonZeroU64, path::Path};

#[derive(Default)]
pub struct Settings {
    pub display: DisplayMode,
    pub memory: MemoryPolicy,
}

impl Settings {
    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&fs::read_to_string(path)?)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        let display = match self.display {
            DisplayMode::Automatic => "automatic",
            DisplayMode::Both => "both",
            DisplayMode::Desktop => "desktop",
            DisplayMode::SteamVr => "steamvr",
        };
        let limit = self.memory.limit_bytes.map_or_else(
            || "off".to_owned(),
            |limit| (limit.get() / 1_000_000).to_string(),
        );
        let order = self
            .memory
            .release_order()
            .map(|resource| match resource {
                Resource::Desktop => "desktop",
                Resource::SteamVr => "steamvr",
                Resource::Images => "images",
            })
            .join(",");
        let data = format!("display={display}\nmemory-limit-mb={limit}\nrelease-order={order}\n");
        let parent = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let temporary = parent.join(format!(
            ".vrcfriendview-settings-{}-{nonce}.tmp",
            std::process::id()
        ));
        let mut file = fs::File::create_new(&temporary)?;
        let result = file
            .write_all(data.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temporary, path));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    pub fn parse(input: &str) -> io::Result<Self> {
        let mut settings = Self::default();
        for (index, line) in input.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let invalid = || {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid setting on line {}", index + 1),
                )
            };
            let (key, value) = line.split_once('=').ok_or_else(invalid)?;
            let value = value.trim();
            match key.trim() {
                "display" => {
                    settings.display = match value {
                        "automatic" => DisplayMode::Automatic,
                        "both" => DisplayMode::Both,
                        "desktop" => DisplayMode::Desktop,
                        "steamvr" => DisplayMode::SteamVr,
                        _ => return Err(invalid()),
                    }
                }
                "memory-limit-mb" => {
                    settings.memory.limit_bytes = if value == "off" {
                        None
                    } else {
                        Some(
                            value
                                .parse::<u64>()
                                .ok()
                                .and_then(|mb| mb.checked_mul(1_000_000))
                                .and_then(NonZeroU64::new)
                                .ok_or_else(invalid)?,
                        )
                    }
                }
                "release-order" => {
                    let order: Vec<_> = value
                        .split(',')
                        .map(|item| match item.trim() {
                            "desktop" => Ok(Resource::Desktop),
                            "steamvr" => Ok(Resource::SteamVr),
                            "images" => Ok(Resource::Images),
                            _ => Err(invalid()),
                        })
                        .collect::<io::Result<_>>()?;
                    if !settings
                        .memory
                        .set_order(order.try_into().map_err(|_| invalid())?)
                    {
                        return Err(invalid());
                    }
                }
                _ => return Err(invalid()),
            }
        }
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_settings_and_reject_invalid_release_orders() {
        let settings = Settings::parse(
            "display=both\nmemory-limit-mb=80\nrelease-order=images, desktop, steamvr",
        )
        .unwrap();
        assert_eq!(settings.display, DisplayMode::Both);
        assert_eq!(settings.memory.limit_bytes.unwrap().get(), 80_000_000);
        assert_eq!(
            settings.memory.release_order(),
            [Resource::Images, Resource::Desktop, Resource::SteamVr]
        );
        assert!(
            Settings::parse("memory-limit-mb=off")
                .unwrap()
                .memory
                .limit_bytes
                .is_none()
        );
        assert!(Settings::parse("release-order=desktop,desktop,images").is_err());
    }
}
