//! A benchmark route: the input script's steps with a header that names the
//! route, its start point and the scene's fingerprint (draws per second of
//! the route's first seconds). The header is comment lines, so a route is
//! also a valid `LARP_INPUT_SCRIPT`.
//!
//! ```text
//! # bench name: Capital
//! # bench start: In front of the fountain
//! # bench build: 0123456789ab
//! # bench fingerprint: 4800 4750 4900
//! 0.500s down A
//! 1.250s stick l 0.5 1
//! ```
#![allow(dead_code)] // wired up by the recorder and the player

use std::time::Duration;

use super::script::{self, Step, What, When};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Route {
    pub name: String,
    pub start_point: String,
    pub fingerprint: Vec<u32>,
    pub steps: Vec<Step>,
}

/// The route in a file's text: the header, then one step a line in seconds.
/// A press becomes a down and an up, which is also what the recorder writes.
pub(super) fn format_route(route: &Route, build: &str) -> String {
    let mut steps: Vec<(Duration, What)> = Vec::new();
    for step in &route.steps {
        let When::Seconds(at) = step.when else { continue };
        match step.what {
            What::Press(bit, held) => {
                steps.push((at, What::Down(bit)));
                steps.push((at + held, What::Up(bit)));
            }
            what => steps.push((at, what)),
        }
    }
    steps.sort_by_key(|(at, _)| *at);
    let fingerprint: Vec<String> = route.fingerprint.iter().map(u32::to_string).collect();
    let mut text = format!(
        "# bench name: {}\n# bench start: {}\n# bench build: {build}\n# bench fingerprint: {}\n",
        route.name,
        route.start_point,
        fingerprint.join(" ")
    );
    for (at, what) in steps {
        text += &format!("{:.3}s {what}\n", at.as_secs_f64());
    }
    text
}

/// The route in `text`, or the first bad line (from 1) and what is wrong.
pub(super) fn parse_route(text: &str) -> Result<Route, (usize, String)> {
    let (mut name, mut start_point, mut fingerprint) = (String::new(), String::new(), None);
    let mut steps = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let number = i + 1;
        if let Some(rest) = line.trim().strip_prefix("# bench ") {
            match rest.split_once(':') {
                Some(("name", value)) => name = value.trim().to_owned(),
                Some(("start", value)) => start_point = value.trim().to_owned(),
                Some(("fingerprint", value)) => {
                    let draws: Result<Vec<u32>, _> = value.split_whitespace().map(str::parse).collect();
                    fingerprint = Some(draws.map_err(|_| (number, "the fingerprint is not a list of numbers".to_owned()))?);
                }
                _ => {}
            }
            continue;
        }
        for step in script::parse(line).map_err(|(_, e)| (number, e))? {
            if !matches!(step.when, When::Seconds(_)) {
                return Err((number, "a route counts in seconds (`<seconds>s`), not frames".to_owned()));
            }
            steps.push(step);
        }
    }
    match fingerprint {
        Some(fingerprint) if !fingerprint.is_empty() => Ok(Route { name, start_point, fingerprint, steps }),
        _ => Err((1, "no `# bench fingerprint:` line with draws per second".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::gameinput::{A, B};

    fn route() -> Route {
        Route {
            name: "Capital".into(),
            start_point: "In front of the fountain".into(),
            fingerprint: vec![4800, 4900],
            steps: vec![
                Step { when: When::Seconds(Duration::from_millis(500)), what: What::Down(A) },
                Step { when: When::Seconds(Duration::from_millis(1250)), what: What::Stick(0, 0.5, 1.0) },
                Step { when: When::Seconds(Duration::from_millis(2000)), what: What::Up(A) },
            ],
        }
    }

    #[test]
    fn a_route_round_trips() {
        let text = format_route(&route(), "0123456789ab");
        assert_eq!(parse_route(&text), Ok(route()));
    }

    #[test]
    fn header_is_comment_lines_the_script_parser_accepts() {
        let text = format_route(&route(), "0123456789ab");
        assert_eq!(script::parse(&text).map(|steps| steps.len()), Ok(3));
    }

    #[test]
    fn a_press_is_written_as_down_and_up() {
        let mut r = route();
        r.steps = vec![Step { when: When::Seconds(Duration::from_secs(1)), what: What::Press(B, Duration::from_millis(150)) }];
        let back = parse_route(&format_route(&r, "x")).unwrap();
        assert_eq!(
            back.steps,
            vec![
                Step { when: When::Seconds(Duration::from_millis(1000)), what: What::Down(B) },
                Step { when: When::Seconds(Duration::from_millis(1150)), what: What::Up(B) },
            ]
        );
    }

    #[test]
    fn missing_fingerprint_is_refused_with_line_one() {
        let err = parse_route("0.500s down A\n").unwrap_err();
        assert_eq!(err.0, 1);
        assert!(err.1.contains("fingerprint"), "{}", err.1);
    }

    #[test]
    fn bad_step_names_its_line() {
        let text = "# bench fingerprint: 4800\n0.5s down A\n1.0s jump\n";
        assert_eq!(parse_route(text).unwrap_err().0, 3);
    }

    #[test]
    fn frame_times_are_refused() {
        let text = "# bench fingerprint: 4800\nf120 press A\n";
        let err = parse_route(text).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("seconds"), "{}", err.1);
    }
}
