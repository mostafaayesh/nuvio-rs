//! Deterministic synthetic-input benchmark driver: `NUVIO_BENCH=1` feeds a fixed key script
//! through the real input loop and exits after `NUVIO_BENCH_MS` (default 8500 ms), so profiling
//! summaries before/after a change cover the same screens with no network/timing scripting.

use nuvio_machine::machine::{Edge, InputEvent, InputKind, Key, Source, Tick};

/// Fixed script: Home strip slides, row switches, Detail open/back (Home-return gate), top bar.
const SCRIPT: &[(u32, Key, Edge)] = &[
    (1800, Key::Right, Edge::Down),
    (1830, Key::Right, Edge::Up),
    (1900, Key::Right, Edge::Down),
    (1930, Key::Right, Edge::Up),
    (2000, Key::Right, Edge::Down),
    (2030, Key::Right, Edge::Up),
    (2100, Key::Left, Edge::Down),
    (2130, Key::Left, Edge::Up),
    (2300, Key::Down, Edge::Down),
    (2330, Key::Down, Edge::Up),
    (2400, Key::Right, Edge::Down),
    (2430, Key::Right, Edge::Up),
    (2500, Key::Left, Edge::Down),
    (2530, Key::Left, Edge::Up),
    (2700, Key::Up, Edge::Down),
    (2730, Key::Up, Edge::Up),
    (2900, Key::Ok, Edge::Down),
    (2930, Key::Ok, Edge::Up),
    (4300, Key::Back, Edge::Down),
    (4330, Key::Back, Edge::Up),
    (4700, Key::Up, Edge::Down),
    (4730, Key::Up, Edge::Up),
    (4800, Key::Right, Edge::Down),
    (4830, Key::Right, Edge::Up),
    (4900, Key::Right, Edge::Down),
    (4930, Key::Right, Edge::Up),
    (5100, Key::Down, Edge::Down),
    (5130, Key::Down, Edge::Up),
    (5300, Key::Right, Edge::Down),
    (5330, Key::Right, Edge::Up),
    (5500, Key::Left, Edge::Down),
    (5530, Key::Left, Edge::Up),
    (5800, Key::Up, Edge::Down),
    (5830, Key::Up, Edge::Up),
];

pub struct Bench {
    enabled: bool,
    end_ms: u32,
    next: usize,
}

impl Bench {
    pub fn from_env() -> Self {
        let enabled = std::env::var_os("NUVIO_BENCH").is_some();
        let end_ms = std::env::var("NUVIO_BENCH_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(8500);
        if enabled {
            crate::profile::mark("bench: script start");
        }
        Self {
            enabled,
            end_ms,
            next: 0,
        }
    }

    /// Synthetic key events whose script time has arrived by `ms`.
    pub fn events(&mut self, ms: u32) -> Vec<InputEvent<u32>> {
        if !self.enabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        while let Some(&(at, key, edge)) = SCRIPT.get(self.next) {
            if at > ms {
                break;
            }
            // Stamped with the delivery tick (not a fake earlier time): the old `ms - 16`
            // made every synthetic press report a constant 16 ms latency.
            out.push(InputEvent {
                at: Tick { ms, dt_us: 16_667 },
                source: Source::Script,
                kind: InputKind::Key {
                    key,
                    sym: 0,
                    wcode: 0,
                    edge,
                    at_edge: false,
                },
            });
            self.next += 1;
        }
        out
    }

    pub fn finished(&self, ms: u32) -> bool {
        self.enabled && ms >= self.end_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_delivers_events_when_due_and_finishes_at_end() {
        let mut bench = Bench {
            enabled: true,
            end_ms: 5000,
            next: 0,
        };
        assert!(bench.events(0).is_empty());
        let first = bench.events(1800);
        assert!(!first.is_empty());
        assert_eq!(first[0].source, Source::Script);
        assert!(!bench.finished(4999));
        assert!(bench.finished(5000));
    }
}
