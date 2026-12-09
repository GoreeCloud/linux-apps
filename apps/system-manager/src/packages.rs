// SPDX-License-Identifier: MIT
//! Opt-in, counts-only package observation. Reuses the fixed shared collector.
use gc_package_inventory::collector::{observe, observe_dpkg, Source, State};

fn row(source: &str, scope: &str, state: State, count: Option<usize>) -> String {
    // All string fields are fixed typed constants from the shared collector.
    let count = if state == State::Observed {
        count.map_or_else(|| "null".into(), |n| n.to_string())
    } else {
        "null".into()
    };
    format!(
        "{{\"source\":\"{}\",\"scope\":\"{}\",\"state\":\"{}\",\"count\":{}}}",
        source,
        scope,
        state.text(),
        count
    )
}

fn observation(source: &str, scope: &str, result: Result<usize, State>) -> String {
    match result {
        Ok(count) => row(source, scope, State::Observed, Some(count)),
        Err(State::Observed) => row(source, scope, State::Unavailable, None),
        Err(state) => row(source, scope, state, None),
    }
}

fn encode(schema: u8, scope: &str, rows: &[String]) -> String {
    format!(
        "{{\"schema_version\":{},\"kind\":\"package_summary\",\"scope\":\"{}\",\"complete_for_all_sources\":false,\"operations_supported\":false,\"sources\":[{}]}}",
        schema, scope, rows.join(",")
    )
}

fn summarize(mut collect: impl FnMut(Source) -> Result<usize, State>) -> String {
    let rows =
        Source::ALL.map(|source| observation(source.source(), source.scope(), collect(source)));
    encode(1, "non_dpkg_application_inventory", &rows)
}

fn summarize_all(
    dpkg: Result<usize, State>,
    mut collect: impl FnMut(Source) -> Result<usize, State>,
) -> String {
    let mut rows = vec![observation("dpkg", "system", dpkg)];
    rows.extend(
        Source::ALL.map(|source| observation(source.source(), source.scope(), collect(source))),
    );
    encode(2, "package_inventory", &rows)
}

pub fn summary() -> String {
    summarize(|source| observe(source).map(|entries| entries.len()))
}

/// Explicit v2 opt-in: no package identity, diagnostic, or action is returned.
pub fn summary_all() -> String {
    summarize_all(observe_dpkg().map(|entries| entries.len()), |source| {
        observe(source).map(|entries| entries.len())
    })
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
    fn all_sources_adds_exact_dpkg_row_without_changing_legacy_contract() {
        let sample = |source| match source {
            Source::FlatpakUser => Ok(0),
            Source::FlatpakSystem => Ok(17),
            Source::Snap => Ok(5),
            Source::Rpm => Err(State::Unavailable),
            Source::Pacman => Err(State::NotInstalled),
        };
        let legacy = summarize(sample);
        let expected = legacy
            .replace(r#""schema_version":1"#, r#""schema_version":2"#)
            .replace("non_dpkg_application_inventory", "package_inventory")
            .replace(
                r#""sources":["#,
                r#""sources":[{"source":"dpkg","scope":"system","state":"observed","count":2532},"#,
            );
        assert_eq!(summarize_all(Ok(2532), sample), expected);
        for state in [State::Unavailable, State::NotInstalled, State::Observed] {
            let out = summarize_all(Err(state), sample);
            let label = if state == State::Observed {
                State::Unavailable
            } else {
                state
            };
            assert!(out.contains(&format!(
                r#"{{"source":"dpkg","scope":"system","state":"{}","count":null}}"#,
                label.text()
            )));
        }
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
