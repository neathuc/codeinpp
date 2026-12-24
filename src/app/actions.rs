use std::time::{Duration, Instant};

/// Actions triggered by multi-key chord shortcuts (Visual Studio style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordAction {
    /// Triggered by `Ctrl+K`, then `D` (or `Ctrl+D`).
    FormatDocument,
}

/// Outcome of processing a key press against the active chord state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordTransition {
    /// Key was not part of a chord and should be handled normally.
    PassThrough,
    /// First key of a chord was pressed (`Ctrl+K`); waiting for second key.
    Armed(&'static str),
    /// Chord completed and triggered an action.
    Triggered(ChordAction),
    /// An armed chord was cancelled (e.g., invalid follow-up key or Escape).
    Cancelled,
}

/// Pure state machine for Visual Studio-style chord shortcuts such as `Ctrl+K, Ctrl+D`.
#[derive(Debug, Default)]
pub struct ChordState {
    armed_since: Option<Instant>,
}

const CHORD_TIMEOUT: Duration = Duration::from_millis(2000);

impl ChordState {
    pub fn new() -> Self {
        Self { armed_since: None }
    }

    pub fn is_armed(&self, now: Instant) -> bool {
        match self.armed_since {
            Some(since) => now.saturating_duration_since(since) <= CHORD_TIMEOUT,
            None => false,
        }
    }

    /// Processes a normalized lowercase ASCII key character with its Control modifier state.
    pub fn handle_key(&mut self, key: char, ctrl: bool, now: Instant) -> ChordTransition {
        if self.is_armed(now) {
            self.armed_since = None;
            if key == 'd' {
                return ChordTransition::Triggered(ChordAction::FormatDocument);
            }
            return ChordTransition::Cancelled;
        }

        // Clear any expired state before checking for a new chord start.
        self.armed_since = None;

        if ctrl && key == 'k' {
            self.armed_since = Some(now);
            return ChordTransition::Armed(
                "(Ctrl+K) was pressed. Waiting for second key of chord (D to Format)...",
            );
        }

        ChordTransition::PassThrough
    }

    pub fn cancel(&mut self) {
        self.armed_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_k_followed_by_d_or_ctrl_d_triggers_format() {
        let mut chord = ChordState::new();
        let t0 = Instant::now();

        let first = chord.handle_key('k', true, t0);
        assert!(matches!(first, ChordTransition::Armed(_)));

        let second = chord.handle_key('d', true, t0 + Duration::from_millis(300));
        assert_eq!(second, ChordTransition::Triggered(ChordAction::FormatDocument));

        // Plain 'd' (after releasing Ctrl) also works cleanly.
        assert!(matches!(
            chord.handle_key('k', true, t0 + Duration::from_secs(1)),
            ChordTransition::Armed(_)
        ));
        assert_eq!(
            chord.handle_key('d', false, t0 + Duration::from_millis(1200)),
            ChordTransition::Triggered(ChordAction::FormatDocument)
        );
    }

    #[test]
    fn expired_or_wrong_second_key_does_not_trigger() {
        let mut chord = ChordState::new();
        let t0 = Instant::now();

        assert!(matches!(chord.handle_key('k', true, t0), ChordTransition::Armed(_)));
        assert_eq!(
            chord.handle_key('x', false, t0 + Duration::from_millis(200)),
            ChordTransition::Cancelled
        );

        assert!(matches!(chord.handle_key('k', true, t0), ChordTransition::Armed(_)));
        // After timeout, pressing 'd' passes through as normal typing.
        assert_eq!(
            chord.handle_key('d', false, t0 + Duration::from_secs(3)),
            ChordTransition::PassThrough
        );
    }
}
