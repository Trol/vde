use std::{fs, path::Path, thread};

use vde_toolkit::{Element, Post, Setting};

use crate::{
    Message, SettingsApp,
    sheet::{Row, Sheet},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub system: String,
    pub kernel: String,
    pub processor: String,
    pub graphics: String,
    pub memory: String,
    pub machine: String,
    pub is_loaded: bool,
}

impl About {
    pub fn look(adapter: Option<String>, post: &Post<Message>) {
        let post = post.clone();

        thread::spawn(move || {
            post.send(Message::About(Box::new(Self::read_here(adapter))));
        });
    }

    pub fn copied(&self) -> String {
        let mut lines = vec![format!("VDE: {VERSION}")];

        for (name, value) in [
            ("System", &self.system),
            ("Kernel", &self.kernel),
            ("Processor", &self.processor),
            ("Graphics", &self.graphics),
            ("Memory", &self.memory),
        ] {
            if !value.is_empty() {
                lines.push(format!("{name}: {value}"));
            }
        }

        lines.join("\n")
    }

    fn read_here(adapter: Option<String>) -> Self {
        let system = ["/etc/os-release", "/usr/lib/os-release"]
            .into_iter()
            .find_map(|path| fs::read_to_string(path).ok())
            .and_then(|text| system_in(&text))
            .unwrap_or_default();
        let kernel = kernel_of(
            &fs::read_to_string("/proc/sys/kernel/ostype").unwrap_or_default(),
            &fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default(),
        );
        let processor = fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| processor_in(&text))
            .unwrap_or_default();
        let graphics = adapter
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| graphics_in(Path::new("/sys/class/drm")))
            .unwrap_or_default();
        let memory = fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| memory_in(&text))
            .unwrap_or_default();
        let machine = ["/proc/sys/kernel/hostname", "/etc/hostname"]
            .into_iter()
            .find_map(|path| fs::read_to_string(path).ok())
            .and_then(|text| first_line(&text))
            .unwrap_or_default();

        Self {
            system,
            kernel,
            processor,
            graphics,
            memory,
            machine,
            is_loaded: true,
        }
    }
}

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let about = &app.about;
    let told = |name: &str, words: &str, value: String| {
        let shown = if value.is_empty() && about.is_loaded {
            "Unknown".to_owned()
        } else {
            value
        };

        Row::of(
            name,
            words,
            Element::setting(name, "", Setting::Told(shown), None),
        )
    };

    let rows = vec![
        told(
            "VDE",
            concat!("version ", env!("CARGO_PKG_VERSION")),
            VERSION.to_owned(),
        ),
        told("System", &about.system, about.system.clone()),
        told("Kernel", &about.kernel, about.kernel.clone()),
        told("Processor", &about.processor, about.processor.clone()),
        told("Graphics", &about.graphics, about.graphics.clone()),
        told("Memory", &about.memory, about.memory.clone()),
        told("Machine", &about.machine, about.machine.clone()),
    ];
    let copy = vec![Row::of(
        "Copy details",
        "For bug reports, without your machine's name",
        Element::setting(
            "Copy details",
            "For bug reports, without your machine's name",
            Setting::Press {
                text: "Copy".to_owned(),
                means: about.is_loaded.then_some(Message::CopyAbout),
            },
            None,
        ),
    )];

    sheet.group("", rows);
    sheet.group("", copy);
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

fn system_in(text: &str) -> Option<String> {
    let mut pretty = None;
    let mut name = None;
    let mut version = None;

    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let value = unquoted(raw.trim());

        if value.is_empty() {
            continue;
        }

        match key.trim() {
            "PRETTY_NAME" => pretty = Some(value),
            "NAME" => name = Some(value),
            "VERSION" => version = Some(value),
            "VERSION_ID" if version.is_none() => version = Some(value),
            _ => {}
        }
    }

    pretty.or_else(|| match (name, version) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name),
        _ => None,
    })
}

fn unquoted(raw: &str) -> String {
    if let Some(inner) = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();

        while let Some(letter) = chars.next() {
            if letter == '\\'
                && let Some(next) = chars.next()
            {
                out.push(next);
            } else {
                out.push(letter);
            }
        }

        return out;
    }

    raw.strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(raw)
        .to_owned()
}

fn kernel_of(ostype: &str, osrelease: &str) -> String {
    let ostype = ostype.trim();
    let osrelease = osrelease.trim();

    match (ostype.is_empty(), osrelease.is_empty()) {
        (false, false) => format!("{ostype} {osrelease}"),
        (false, true) => ostype.to_owned(),
        (true, false) => osrelease.to_owned(),
        (true, true) => String::new(),
    }
}

fn processor_in(text: &str) -> Option<String> {
    let mut model = None;
    let mut fallback = None;
    let mut count = 0_usize;

    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match key {
            "processor" => count += 1,

            "model name" if model.is_none() && !value.is_empty() => {
                model = Some(collapsed(value));
            }

            "Model" | "Hardware" | "uarch" if fallback.is_none() && !value.is_empty() => {
                fallback = Some(collapsed(value));
            }

            _ => {}
        }
    }

    let model = model.or(fallback)?;

    Some(if count > 1 {
        format!("{model} × {count}")
    } else {
        model
    })
}

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn memory_in(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("MemTotal:") else {
            continue;
        };
        let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;

        return Some(sized_kib(kib));
    }

    None
}

fn sized_kib(kib: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];

    let mut left = kib as f64;
    let mut unit = 0;

    while left >= 1024.0 && unit + 1 < UNITS.len() {
        left /= 1024.0;
        unit += 1;
    }

    if unit > 0 && left < 100.0 {
        format!("{left:.1} {}", UNITS[unit])
    } else {
        format!("{left:.0} {}", UNITS[unit])
    }
}

fn graphics_in(drm: &Path) -> Option<String> {
    let mut cards: Vec<_> = fs::read_dir(drm)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix("card"))
                .is_some_and(|rest| {
                    !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
        .collect();

    cards.sort_by_key(|entry| entry.file_name());

    for card in cards {
        let device = card.path().join("device");
        let vendor = fs::read_to_string(device.join("vendor")).ok();
        let product = fs::read_to_string(device.join("device")).ok();

        if let (Some(vendor), Some(product)) = (vendor, product) {
            let vendor = vendor.trim();
            let product = product.trim();

            if !vendor.is_empty() && !product.is_empty() {
                return Some(pci_name(vendor, product));
            }
        }
    }

    None
}

fn pci_name(vendor: &str, device: &str) -> String {
    let maker = match vendor.to_ascii_lowercase().as_str() {
        "0x1002" => Some("AMD"),
        "0x8086" => Some("Intel"),
        "0x10de" => Some("NVIDIA"),
        "0x1af4" => Some("VirtIO"),
        _ => None,
    };

    match maker {
        Some(maker) => format!("{maker} ({device})"),
        None => format!("{vendor}:{device}"),
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, thread};

    use vde_config::Settings;

    use super::{
        About, fill, graphics_in, kernel_of, memory_in, pci_name, processor_in, system_in,
    };
    use crate::{SettingsApp, sheet::Body};

    #[test]
    fn os_release_prefers_pretty_name_and_unquotes_it() {
        assert_eq!(
            system_in("# comment\nNAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch \\\"Test\\\" Linux\"\n"),
            Some("Arch \"Test\" Linux".to_owned())
        );
        assert_eq!(
            system_in("NAME='Debian'\nVERSION_ID=13\n"),
            Some("Debian 13".to_owned())
        );
        assert_eq!(system_in(""), None);
    }

    #[test]
    fn processor_kernel_and_memory_are_read_from_proc_text() {
        let cpu = "processor\t: 0\nmodel name\t: AMD  Ryzen 7\nSerial\t\t: 0000123456789\n\n\
                   processor\t: 1\nmodel name\t: AMD  Ryzen 7\n";
        let mem = "MemTotal:       32845120 kB\nMemFree:         1000000 kB\n";

        assert_eq!(processor_in(cpu), Some("AMD Ryzen 7 × 2".to_owned()));
        assert!(!processor_in(cpu).unwrap().contains("123456789"));
        assert_eq!(kernel_of("Linux\n", "6.12.1\n"), "Linux 6.12.1");
        assert_eq!(memory_in(mem), Some("31.3 GiB".to_owned()));
        assert_eq!(
            memory_in("MemTotal: 524288 kB\n"),
            Some("512 MiB".to_owned())
        );
        assert_eq!(pci_name("0x1002", "0x744c"), "AMD (0x744c)");
    }

    #[test]
    fn graphics_fallback_reads_pci_ids_from_drm_cards_only() {
        let folder = env::temp_dir().join(format!(
            "vde-about-drm-{}-{:?}",
            process::id(),
            thread::current().id()
        ));
        let connector = folder.join("card0-DP-1/device");
        let card = folder.join("card0/device");

        fs::create_dir_all(&connector).unwrap();
        fs::create_dir_all(&card).unwrap();
        fs::write(connector.join("vendor"), "0x9999\n").unwrap();
        fs::write(connector.join("device"), "0x1111\n").unwrap();
        fs::write(card.join("vendor"), "0x1002\n").unwrap();
        fs::write(card.join("device"), "0x744c\n").unwrap();

        assert_eq!(graphics_in(&folder), Some("AMD (0x744c)".to_owned()));

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn copied_text_leaves_out_the_machine_name_and_other_private_details() {
        let about = About {
            system: "Example Linux".to_owned(),
            kernel: "Linux 6.12.0".to_owned(),
            processor: "Example CPU × 8".to_owned(),
            graphics: "Example GPU".to_owned(),
            memory: "16.0 GiB".to_owned(),
            machine: "secret-workstation".to_owned(),
            is_loaded: true,
        };
        let copied = about.copied();

        assert!(copied.contains(concat!("VDE: ", env!("CARGO_PKG_VERSION"))));
        assert!(copied.contains("System: Example Linux"));
        assert!(copied.contains("Kernel: Linux 6.12.0"));
        assert!(copied.contains("Processor: Example CPU × 8"));
        assert!(copied.contains("Graphics: Example GPU"));
        assert!(copied.contains("Memory: 16.0 GiB"));
        assert!(!copied.contains("secret-workstation"));
        assert!(!copied.contains("Machine"));
    }

    #[test]
    fn every_about_row_is_found_by_settings_search() {
        let mut sheet = crate::sheet::Sheet::of(&Settings::default());
        let app = SettingsApp {
            about: About {
                system: "Example OS".to_owned(),
                kernel: "Linux 6.12".to_owned(),
                processor: "Example CPU".to_owned(),
                graphics: "Example GPU".to_owned(),
                memory: "16.0 GiB".to_owned(),
                machine: "host".to_owned(),
                is_loaded: true,
            },
            ..SettingsApp::default()
        };

        fill(&mut sheet, &app);

        let rows: Vec<_> = sheet
            .groups
            .iter()
            .flat_map(|group| match &group.body {
                Body::Rows(rows) => rows.as_slice(),
                Body::Free(_) => &[],
            })
            .collect();

        for word in [
            "vde",
            "version",
            "system",
            "kernel",
            "processor",
            "graphics",
            "memory",
            "machine",
            "copy",
        ] {
            let sought = [word.to_owned()];

            assert!(
                rows.iter().any(|row| row.is_about(&sought)),
                "missing row for {word}"
            );
        }
    }
}
