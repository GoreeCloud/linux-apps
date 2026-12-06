// SPDX-License-Identifier: MIT
//! Opt-in, counts-only package observation. Reuses the fixed shared collector.
use gc_package_inventory::collector::{observe, Source, State};

fn row(source: Source, state: State, count: Option<usize>) -> String {
    // All string fields are fixed typed constants from the shared collector.
    let count = if state == State::Observed {
        count.map_or_else(|| "null".into(), |n| n.to_string())
    } else {
        "null".into()
    };
    format!(
        "{{\"source\":\"{}\",\"scope\":\"{}\",\"state\":\"{}\",\"count\":{}}}",
        source.source(),
        source.scope(),
        state.text(),
        count
    )
}

fn summarize(mut collect: impl FnMut(Source) -> Result<usize, State>) -> String {
    let rows = Source::ALL.map(|source| match collect(source) {
        Ok(count) => row(source, State::Observed, Some(count)),
        Err(State::Observed) => row(source, State::Unavailable, None),
        Err(state) => row(source, state, None),
    });
    format!(
        "{{\"schema_version\":1,\"kind\":\"package_summary\",\"scope\":\"non_dpkg_application_inventory\",\"complete_for_all_sources\":false,\"operations_supported\":false,\"sources\":[{}]}}",
        rows.join(",")
    )
}

pub fn summary() -> String {
    summarize(|source| observe(source).map(|entries| entries.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_scope_and_privacy_contract() {
        let mut seen = Vec::new();
        let out = summarize(|source| {
            seen.push(source);
            match source {
                Source::FlatpakUser => Ok(0),
                Source::FlatpakSystem => Ok(17),
                Source::Snap => Ok(5),
                Source::Rpm => Err(State::Unavailable),
                Source::Pacman => Err(State::NotInstalled),
            }
        });
        assert_eq!(seen, Source::ALL);
        assert_eq!(
            out,
            concat!(
                r#"{"schema_version":1,"kind":"package_summary","scope":"non_dpkg_application_inventory","complete_for_all_sources":false,"operations_supported":false,"sources":["#,
                r#"{"source":"flatpak","scope":"user","state":"observed","count":0},"#,
                r#"{"source":"flatpak","scope":"system","state":"observed","count":17},"#,
                r#"{"source":"snap","scope":"system","state":"observed","count":5},"#,
                r#"{"source":"rpm","scope":"system","state":"unavailable","count":null},"#,
                r#"{"source":"pacman","scope":"system","state":"not_installed","count":null}]}"#
            )
        );
    }

    #[test]
    fn contradictory_observed_error_is_unavailable() {
        let out = summarize(|_| Err(State::Observed));
        assert_eq!(
            out.matches(r#""state":"unavailable","count":null"#).count(),
            5
        );
        assert!(!out.contains(r#""state":"observed""#));
    }
}
