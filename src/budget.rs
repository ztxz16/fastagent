use crate::{Args, Stats};
#[cfg(test)]
use clap::Parser;
#[cfg(test)]
use std::time::Duration;
use std::time::Instant;
pub(crate) fn turns_left(a: &Args, st: &Stats) -> u64 {
    a.turns.saturating_sub(st.turns)
}
pub(crate) fn remaining(args: &Args, st: &Stats) -> u64 {
    args.max_output.saturating_sub(st.usage.output)
}

/// Track progress between complete tool batches. A cue is advice only. It
/// never changes the requested effort, the budget, or the stopping rules.
#[derive(Default)]
pub(crate) struct Pacing {
    edits: u64,
    turn: u64,
    tokens: u64,
    warned: bool,
    warned_pipe: bool,
}
impl Pacing {
    pub(crate) fn cue(&mut self, a: &Args, st: &Stats, seconds: u64) -> Option<&'static str> {
        if a.read_only {
            return None;
        }
        let mem = &st.memory;
        let last = mem.checks.back().filter(|e| e.step == st.turns);
        let editing = self.edits != mem.changes_seen;
        let plateau = st.turns.saturating_sub(self.turn) >= 10
            || st.usage.output.saturating_sub(self.tokens) >= 8_000;
        let urgent = remaining(a, st) < 11000
            || turns_left(a, st) <= 9
            || a.max_input.saturating_sub(st.usage.input) < 200000
            || seconds < 110;
        let periodic = st.turns.is_multiple_of(16);
        let masked = !self.warned_pipe
            && last.is_some_and(|e| e.code == Some(0) && e.outcome == "unconfirmed" && e.current);
        let stalled = a.require_patch && !editing && last.is_none() && plateau;
        let notify = (urgent && !self.warned) || periodic || masked || stalled;
        if editing || last.is_some() || notify {
            self.turn = st.turns;
            self.tokens = st.usage.output;
            self.edits = mem.changes_seen;
        }
        if !notify {
            return None;
        }
        if urgent {
            self.warned = true;
            return Some(
                "Finish the highest-priority gap. Verify the diff and the critical case, then report any limitations.",
            );
        }
        if masked {
            self.warned_pipe = true;
            return Some(
                "Exit 0 alone did not confirm a test pass. For the next check use a direct runner with a focused selector and a visible summary. Avoid pipes.",
            );
        }
        if mem.current_failure() {
            return Some(
                "A check reported failure on these files. Isolate the first failing assertion and fix its cause. A passing subset may miss it.",
            );
        }
        if st.review_after_turn.is_some() {
            return Some(
                "Close the review. Check the most likely uncovered case directly. If the requirements hold, report results now. Avoid speculative changes.",
            );
        }
        if mem.changes_seen == 0 && a.require_patch {
            return Some(
                "No edit observed. Turn the first concrete requirement into a small failing example or make the first edit. Batch any necessary lookups.",
            );
        }
        if !mem.has_check() {
            return Some(
                "Exercise the current change with a focused assertion before exploring further. Check a real caller.",
            );
        }
        Some("Check any remaining requirements against the diff. Finish once those checks pass.")
    }
}
/// Reserve the last part of a generation budget for code and tests.
/// CED can otherwise spend an entire response budget on one decision.
pub(crate) fn mode<'a>(a: &'a Args, st: &Stats, same: u32) -> &'a str {
    if a.effort != "adaptive" {
        return &a.effort;
    }
    let left = remaining(a, st);
    if left < 1800 {
        return "off";
    }
    if same > 0 {
        return "low";
    }
    if left > a.max_output / 4 && st.turns >= 3 && st.turns.is_multiple_of(3) {
        return "low";
    }
    "off"
}
pub(crate) fn review_due(a: &Args, st: &Stats, finished: bool) -> bool {
    a.review
        && !a.read_only
        && st.review_after_turn.is_none()
        && st.turns > 0
        && a.turns.saturating_sub(st.turns) >= 4
        && remaining(a, st) >= 4096
        && a.max_input.saturating_sub(st.usage.input) >= 64000
        && (finished
            || st.turns >= a.turns / 3 * 2
            || st.usage.output >= a.max_output / 3 * 2
            || st.usage.input >= a.max_input / 10 * 6)
}
pub(crate) fn should_stop(args: &Args, st: &Stats, deadline: Instant) -> Option<&'static str> {
    if Instant::now() >= deadline {
        Some("time_limit")
    } else if remaining(args, st) == 0 {
        Some("output_limit")
    } else if st.usage.input >= args.max_input {
        Some("input_limit")
    } else if st.turns >= args.turns {
        Some("turn_limit")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args() -> Args {
        Args::try_parse_from([
            "fastagent",
            "--stdio",
            "--model",
            "mock",
            "--base-url",
            "http://localhost:8080",
            "task",
        ])
        .unwrap()
    }
    #[test]
    fn adaptive_reserve() {
        let mut a = args();
        let mut st = Stats::default();
        assert_eq!(mode(&a, &st, 0), "off");
        st.turns = 3;
        assert_eq!(mode(&a, &st, 0), "low");
        st.usage.output = a.max_output * 3 / 4;
        assert_eq!(mode(&a, &st, 0), "off");
        assert_eq!(mode(&a, &st, 1), "low");
        a.effort = "default".into();
        assert_eq!(mode(&a, &st, 0), "default");
    }
    #[test]
    fn review_uses_one_shared_budget() {
        let mut a = args();
        let mut st = Stats {
            turns: 15,
            ..Default::default()
        };
        assert!(!review_due(&a, &st, true));
        a.review = true;
        assert!(review_due(&a, &st, true));
        assert!(!review_due(&a, &st, false));
        st.usage.input = a.max_input * 6 / 10;
        assert!(review_due(&a, &st, false));
        st.review_after_turn = Some(st.turns);
        assert!(!review_due(&a, &st, true));
        st.review_after_turn = None;
        st.usage.output = a.max_output - 100;
        assert!(!review_due(&a, &st, true));
    }
    #[test]
    fn separate_budgets() {
        let a = args();
        let t = Instant::now();
        let end = t + Duration::from_secs(30);
        let mut st = Stats::default();
        assert_eq!(should_stop(&a, &st, end), None);
        assert_eq!(should_stop(&a, &st, t), Some("time_limit"));
        st.turns = a.turns;
        assert_eq!(should_stop(&a, &st, end), Some("turn_limit"));
        st.usage.input = a.max_input;
        assert_eq!(should_stop(&a, &st, end), Some("input_limit"));
        st.usage.output = a.max_output + 10;
        assert_eq!(should_stop(&a, &st, end), Some("output_limit"));
    }
    #[test]
    fn expensive_exploration_is_advisory_and_resets_on_progress() {
        let mut a = args();
        a.require_patch = true;
        let mut st = Stats {
            turns: 3,
            ..Default::default()
        };
        let mut p = Pacing::default();
        st.usage.output = 8100;
        assert!(p.cue(&a, &st, 500).unwrap().contains("No edit"));
        st.turns += 1;
        assert!(p.cue(&a, &st, 500).is_none());
        st.usage.output += 9000;
        st.memory.changes_seen = 1;
        assert!(p.cue(&a, &st, 500).is_none());
        st.turns += 10;
        assert!(p.cue(&a, &st, 500).unwrap().contains("focused assertion"));
        st.turns += 1;
        assert!(p.cue(&a, &st, 20).is_some());
        assert!(p.cue(&a, &st, 19).is_none());
        a.read_only = true;
        st.turns = 16;
        assert!(p.cue(&a, &st, 5).is_none());
    }
}
