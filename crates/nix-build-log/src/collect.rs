//! The observer that is always on: it turns the event stream into the
//! `built` list a [`crate::BuildRecord`] is reduced from.

use crate::{BuildEvent, BuildObserver, DrvPath};

/// Accumulates the derivations that entered a build, in stream order,
/// without duplicates.
///
/// nix can report the same derivation more than once (a retry, a
/// second output being realised), and a caller counting builds or
/// pushing outputs wants each one once.
#[derive(Debug, Default)]
pub struct Collector {
  built: Vec<DrvPath>,
}

impl Collector {
  /// An empty collector.
  #[must_use]
  pub const fn new() -> Self {
    Self { built: Vec::new() }
  }

  /// The derivations seen so far, in the order they started.
  #[must_use]
  pub fn built(&self) -> &[DrvPath] {
    &self.built
  }

  /// Take the derivations seen so far, leaving the collector empty.
  #[must_use]
  pub fn take(&mut self) -> Vec<DrvPath> {
    std::mem::take(&mut self.built)
  }
}

impl BuildObserver for Collector {
  fn observe(&mut self, event: &BuildEvent) {
    match *event {
      BuildEvent::Building { ref drv } => {
        if !self.built.contains(drv) {
          self.built.push(drv.clone());
        }
      },
    }
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use super::*;

  fn drv(name: &str) -> DrvPath {
    DrvPath::new(&format!("/nix/store/{name}.drv"))
      .expect("the test path ends in .drv")
  }

  #[test]
  fn builds_are_recorded_in_stream_order() {
    let mut collector = Collector::new();

    collector.observe(&BuildEvent::Building { drv: drv("a") });
    collector.observe(&BuildEvent::Building { drv: drv("b") });

    assert_eq!(collector.built(), [drv("a"), drv("b")]);
  }

  #[test]
  fn a_derivation_reported_twice_is_recorded_once() {
    let mut collector = Collector::new();

    collector.observe(&BuildEvent::Building { drv: drv("a") });
    collector.observe(&BuildEvent::Building { drv: drv("a") });

    assert_eq!(collector.built(), [drv("a")]);
  }

  #[test]
  fn taking_leaves_the_collector_empty() {
    let mut collector = Collector::new();
    collector.observe(&BuildEvent::Building { drv: drv("a") });

    assert_eq!(collector.take(), vec![drv("a")]);
    assert!(collector.built().is_empty());
  }
}
