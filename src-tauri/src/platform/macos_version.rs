use super::{external_command, output_with_timeout};
use std::{io, process::Output, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MacOsVersion {
    pub major: u32,
    pub product: String,
}

fn parse_version(stdout: &[u8]) -> Option<MacOsVersion> {
    let product = std::str::from_utf8(stdout).ok()?.trim();
    let mut parts = product.split('.');
    let number = |part: &str| {
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<u32>().ok()
    };
    let major = number(parts.next()?)?;
    number(parts.next()?)?;
    if let Some(patch) = parts.next() {
        number(patch)?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(MacOsVersion {
        major,
        product: product.to_owned(),
    })
}

pub(crate) fn macos_product_version() -> Option<MacOsVersion> {
    read_version(
        cfg!(all(target_os = "macos", target_arch = "aarch64")),
        || {
            output_with_timeout(
                external_command("/usr/bin/sw_vers").arg("-productVersion"),
                Duration::from_secs(1),
            )
        },
    )
}

fn read_version(
    apple_silicon: bool,
    query: impl FnOnce() -> io::Result<Output>,
) -> Option<MacOsVersion> {
    if !apple_silicon {
        return None;
    }
    let output = query().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_version(&output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_version_preserves_minor_and_patch_for_display() {
        for (raw, major) in [
            ("12.7.6\n", 12),
            ("13.6", 13),
            ("14.0", 14),
            (" 27.3\r\n", 27),
        ] {
            let version = parse_version(raw.as_bytes()).unwrap();
            assert_eq!(version.major, major);
            assert_eq!(version.product, raw.trim());
        }
    }

    #[test]
    fn malformed_product_version_is_unknown() {
        for raw in [
            "",
            "13",
            "13.",
            "13..2",
            "13.1.2.3",
            "+13.1",
            "13.6beta",
            "13.0\n14.0",
            "4294967296.0",
            "13.4294967296",
            "13.1.4294967296",
        ] {
            assert_eq!(parse_version(raw.as_bytes()), None, "{raw:?}");
        }
        assert_eq!(parse_version(b"13.6\xff"), None);
    }

    #[test]
    fn other_platforms_skip_query_and_timeout_is_unknown() {
        assert_eq!(read_version(false, || panic!("unexpected sw_vers")), None);
        assert_eq!(
            read_version(true, || Err(io::ErrorKind::TimedOut.into())),
            None
        );
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn reads_host_product_version_and_ignores_failed_command_output() {
        use std::os::unix::process::ExitStatusExt;
        let mut output = external_command("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            macos_product_version().unwrap().product,
            std::str::from_utf8(&output.stdout).unwrap().trim()
        );
        output.status = std::process::ExitStatus::from_raw(1 << 8);
        assert_eq!(read_version(true, || Ok(output)), None);
    }
}
