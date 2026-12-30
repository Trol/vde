use std::{fs, path::Path};

pub fn kernel() -> String {
    kernel_of(
        &fs::read_to_string("/proc/sys/kernel/ostype").unwrap_or_default(),
        &fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default(),
    )
}

pub fn graphics(adapter: Option<&str>) -> String {
    adapter
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .or_else(|| graphics_in(Path::new("/sys/class/drm")))
        .unwrap_or_default()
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

    use super::{graphics_in, kernel_of, pci_name};

    #[test]
    fn the_kernel_is_named_by_its_kind_and_release() {
        assert_eq!(kernel_of("Linux\n", "6.12.1\n"), "Linux 6.12.1");
        assert_eq!(kernel_of("", "6.12.1"), "6.12.1");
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
}
