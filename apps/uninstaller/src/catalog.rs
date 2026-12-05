// SPDX-License-Identifier: MIT
//! Read-only multi-manager catalog. Non-dpkg sources never authorize removal.
use crate::{inventory, json_string, Package};
use gc_package_inventory::{
    collector::{observe, Source, State},
    Entry,
};
use std::path::Path;

fn entry_json(entry: &Entry) -> String {
    format!(
            "{{\"id\":{},\"name\":{},\"architecture\":{},\"version\":{},\"source\":{},\"scope\":{},\"revision\":{},\"installed_kib\":null,\"held\":null,\"protected_or_uncertain\":true,\"preview_supported\":false}}",
            json_string(&entry.id), json_string(&entry.name), json_string(&entry.arch),
            json_string(&entry.version), json_string(entry.source), json_string(entry.scope),
            json_string(&entry.revision)
        )
}

fn source_status(source: &str, scope: &str, state: State, count: usize) -> String {
    let count = if matches!(state, State::Observed) {
        count.to_string()
    } else {
        "null".into()
    };
    format!(
        "{{\"source\":{},\"scope\":{},\"state\":{},\"count\":{}}}",
        json_string(source),
        json_string(scope),
        json_string(state.text()),
        count
    )
}

fn append(
    source: &str,
    scope: &str,
    result: Result<Vec<Entry>, State>,
    rows: &mut Vec<String>,
    statuses: &mut Vec<String>,
) {
    match result {
        Ok(entries) => {
            statuses.push(source_status(source, scope, State::Observed, entries.len()));
            rows.extend(entries.iter().map(entry_json));
        }
        Err(state) => statuses.push(source_status(source, scope, state, 0)),
    }
}

pub fn catalog() -> String {
    let mut rows = Vec::new();
    let mut statuses = Vec::new();
    match inventory() {
        Ok(items) => {
            statuses.push(source_status(
                "dpkg",
                "system",
                State::Observed,
                items.len(),
            ));
            rows.extend(items.iter().map(Package::json));
        }
        Err(_) => {
            let state = if Path::new("/var/lib/dpkg/status").exists() {
                State::Unavailable
            } else {
                State::NotInstalled
            };
            statuses.push(source_status("dpkg", "system", state, 0));
        }
    }
    for source in Source::ALL {
        append(
            source.source(),
            source.scope(),
            observe(source),
            &mut rows,
            &mut statuses,
        );
    }
    format!("{{\"schema_version\":1,\"kind\":\"application_catalog\",\"complete_for_all_sources\":false,\"execution_allowed\":false,\"sources\":[{}],\"rows\":[{}]}}",statuses.join(","),rows.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_package_inventory::{flatpak, os_id, pacman_rows, rpm_rows, snap};
    #[test]
    fn flatpak_identity_includes_scope_and_branch() {
        let input = "org.example.App\tx86_64\tstable\t1.0\norg.example.App\tx86_64\tbeta\t\n";
        let a = flatpak(input, "user").unwrap();
        let b = flatpak(input, "system").unwrap();
        assert_ne!(a[0].id, b[0].id);
        assert_ne!(a[0].id, a[1].id);
        assert_eq!(a[1].version, "Unknown");
        assert!(entry_json(&a[0]).contains("\"preview_supported\":false"));
        assert!(flatpak("", "user").unwrap().is_empty());
    }
    #[test]
    fn flatpak_rejects_bad_or_duplicate_rows() {
        let row = "org.example.App\tx86_64\tstable\t1.0\n";
        assert!(flatpak(&format!("{row}{row}"), "system").is_err());
        for s in [
            "../../app\tx86_64\tstable\t1",
            "org.App\tx86_64\t../../branch\t1",
            "org.App\tarch\tstable",
            "org.App\tarch\tstable\tbad\u{0001}",
        ] {
            assert!(flatpak(s, "user").is_err());
        }
    }
    #[test]
    fn snap_active_revision_identity() {
        let s =
            "Name Version Rev Tracking Publisher Notes\nsample 1.2 x1 latest/stable publisher -\n";
        let rows = snap(s).unwrap();
        assert_eq!(rows[0].id, "snap:system:sample:x1");
        assert!(entry_json(&rows[0]).contains("\"protected_or_uncertain\":true"));
        assert_eq!(rows[0].arch, "Unknown");
    }
    #[test]
    fn snap_rejects_missing_header_extra_fields_and_duplicates() {
        let h = "Name Version Rev Tracking Publisher Notes\n";
        let r = "sample 1.0 1 latest/stable publisher -\n";
        assert!(snap("").is_err());
        assert!(snap(r).is_err());
        assert!(snap(&format!("{h}{r}{r}")).is_err());
        assert!(snap(&format!("{h}sample 1 1 tracking publisher - extra")).is_err());
        assert!(snap(h).unwrap().is_empty());
    }
    #[test]
    fn unavailable_is_not_empty() {
        let mut rows = vec![];
        let mut sources = vec![];
        append(
            "snap",
            "system",
            Err(State::Unavailable),
            &mut rows,
            &mut sources,
        );
        assert!(rows.is_empty());
        assert!(sources[0].contains("\"count\":null"));
        assert!(sources[0].contains("\"state\":\"unavailable\""));
    }

    #[test]
    fn distro_gate_is_exact_and_refuses_ambiguous_ids() {
        assert_eq!(
            os_id("ID=zorin\nID_LIKE=\"ubuntu debian\"\n"),
            Some("zorin")
        );
        assert_eq!(os_id("ID=\"fedora\"\n"), Some("fedora"));
        assert_eq!(os_id("ID=arch\nID=fedora\n"), None);
        assert_eq!(os_id("ID=../arch\n"), None);
    }

    #[test]
    fn rpm_catalog_preserves_full_nevra() {
        let rows = rpm_rows("sample\tx86_64\t0\t1.0~rc1\t2.fc42\nsample\tx86_64\t1\t1.0\t2.fc42\nsample\ti686\t1\t1.0\t2.fc42\n").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "rpm:system:sample:x86_64:0:1.0~rc1:2.fc42");
        assert_ne!(rows[1].id, rows[2].id);
        assert!(entry_json(&rows[0]).contains("\"preview_supported\":false"));
        assert!(rpm_rows("").unwrap().is_empty());
        assert!(rpm_rows("gpg-pubkey\t(none)\t0\tabc\t123\n").is_ok());
    }

    #[test]
    fn rpm_rejects_bad_or_duplicate_rows() {
        let row = "sample\tx86_64\t0\t1.0\t1\n";
        assert!(rpm_rows(&format!("{row}{row}")).is_err());
        for bad in [
            "../x\tx86_64\t0\t1\t1",
            "x\tarch\t-1\t1\t1",
            "x\tarch\t00\t1\t1",
            "x\tarch\t0\t1:2\t1",
            "x\tarch\t0\t1\t1\tmore",
            "x\t(none)\t0\t1\t1",
            "\n",
        ] {
            assert!(rpm_rows(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pacman_identity_and_unknown_arch() {
        let rows = pacman_rows("sample 1:2.0-3\nother 1.0-1\n").unwrap();
        assert_eq!(rows[0].id, "pacman:system:sample");
        assert_eq!(rows[0].arch, "Unknown");
        assert_eq!(rows[0].version, "1:2.0-3");
        assert!(entry_json(&rows[0]).contains("\"protected_or_uncertain\":true"));
        assert!(pacman_rows("").unwrap().is_empty());
    }

    #[test]
    fn pacman_rejects_bad_or_duplicate_rows() {
        for bad in [
            "x 1-1\nx 2-1",
            "../x 1-1",
            "x 1-1 extra",
            "x 1:2:3-1",
            "x -1:2-1",
            "x 1",
            "x  1-1",
            "\n",
        ] {
            assert!(pacman_rows(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn observed_synthetic_package_queries_preserve_identity() {
        // Actual nonroot Ubuntu RPM 4.18.2 and Pacman 6.0.2
        // package-file and private populated database query outputs.
        let rpm = rpm_rows("gc-synthetic\tnoarch\t2\t1.2.3\t4\n").unwrap();
        assert_eq!(rpm[0].id, "rpm:system:gc-synthetic:noarch:2:1.2.3:4");
        assert_eq!(rpm[0].version, "2:1.2.3-4");
        let pac = pacman_rows("gc-synthetic 2:1.2.3-4\n").unwrap();
        assert_eq!(pac[0].id, "pacman:system:gc-synthetic");
        assert_eq!(pac[0].version, rpm[0].version);
        assert_eq!(pac[0].arch, "Unknown");
        assert!(pacman_rows("gc-synthetic 1.2.3-4.1\n").is_ok());
    }

    #[test]
    fn pacman_requires_nonempty_version_and_numeric_release() {
        for version in [
            "-", "-1", "1-", "1-abc", "1-1.", "1-.1", "1-1..2", "1-2-3", "1:1-", "1:1-2^3",
        ] {
            assert!(
                pacman_rows(&format!("sample {version}\n")).is_err(),
                "{version}"
            );
        }
    }
}
