//! The simulation toolbar: Load, Run for a while, Run all, Restart.
//!
//! nvc 1.23 can't pause a simulation and carry on later while recording a
//! waveform (its interactive shell has no `add wave`). So each step
//! simulates again from time 0 to the new end time. VHDL simulation is
//! deterministic, so the result is the same as carrying on, like replaying
//! a test vector file to a later point. This module decides where each
//! run should stop; no GUI code, so it can be tested.

use studio_core::SimTime;

/// What a toolbar button asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimAction {
    /// Build and set up the simulation at time 0, so signals can be chosen
    /// before anything runs.
    Load,
    /// Simulate for the run length more.
    Step,
    /// Simulate until the testbench ends (or its `stop_time`).
    RunAll,
    /// Back to time 0 (same as Load).
    Restart,
}

/// How far a testbench has been simulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reached {
    /// Up to this time.
    Time(SimTime),
    /// To its end: it stopped by itself, or at its `stop_time`.
    End,
}

/// The toolbar's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimControls {
    /// The run-length box, e.g. `"100 ns"`.
    pub run_length: String,
    /// The testbench (its top entity) and how far it got.
    reached: Option<(String, Reached)>,
}

impl Default for SimControls {
    fn default() -> SimControls {
        SimControls {
            run_length: "100 ns".to_string(),
            reached: None,
        }
    }
}

impl SimControls {
    /// The run length, if the box holds a valid time above zero.
    pub fn run_length(&self) -> Option<SimTime> {
        SimTime::parse(&self.run_length).filter(|time| time.femtoseconds > 0)
    }

    /// How far testbench `top` has been simulated, if at all.
    pub fn reached(&self, top: &str) -> Option<Reached> {
        match &self.reached {
            Some((name, reached)) if name.eq_ignore_ascii_case(top) => Some(*reached),
            _ => None,
        }
    }

    /// Where the run for `action` on testbench `top` should stop: a time,
    /// or `None` for "until it ends by itself". `config_stop` is the
    /// testbench's `stop_time` from project.toml. Err explains why the
    /// action can't be done.
    pub fn stop_at(&self, action: SimAction, top: &str, config_stop: Option<SimTime>) -> Result<Option<SimTime>, String> {
        match action {
            SimAction::Load | SimAction::Restart => Ok(Some(SimTime::ZERO)),
            SimAction::RunAll => Ok(config_stop),
            SimAction::Step => {
                let length = self
                    .run_length()
                    .ok_or_else(|| format!("'{}' isn't a run length; try e.g. 100 ns or 2 us", self.run_length))?;
                let from = match self.reached(top) {
                    Some(Reached::Time(time)) => time,
                    Some(Reached::End) => {
                        return Err(format!("{top} already ran to the end. Restart to simulate it again."));
                    }
                    None => SimTime::ZERO,
                };
                let to = from
                    .femtoseconds
                    .checked_add(length.femtoseconds)
                    .ok_or("that's further than nvc can simulate")?;
                // Past the testbench's own stop_time is the same as Run all.
                Ok(Some(match config_stop {
                    Some(stop) if stop.femtoseconds <= to => return Ok(Some(stop)),
                    _ => SimTime::from_femtoseconds(to),
                }))
            }
        }
    }

    /// Records a finished run of `top` that was asked to stop at
    /// `stop_at` (as returned by [`SimControls::stop_at`]).
    /// `config_stop` as for `stop_at`.
    pub fn finished(&mut self, top: &str, stop_at: Option<SimTime>, config_stop: Option<SimTime>) {
        let reached = match stop_at {
            Some(time) if Some(time) != config_stop => Reached::Time(time),
            _ => Reached::End,
        };
        self.reached = Some((top.to_string(), reached));
    }

    /// Forgets how far things got (e.g. another project was opened).
    pub fn reset(&mut self) {
        self.reached = None;
    }
}

/// Short text for the job, e.g. "Load top_tb" or "Run top_tb to 300 ns".
pub fn describe(action: SimAction, name: &str, stop_at: Option<SimTime>) -> String {
    match (action, stop_at) {
        (SimAction::Load, _) => format!("Load {name}"),
        (SimAction::Restart, _) => format!("Restart {name}"),
        (_, Some(time)) => format!("Run {name} to {time}"),
        (_, None) => format!("Run {name} to the end"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ns(value: u64) -> SimTime {
        SimTime::from_femtoseconds(value * 1_000_000)
    }

    #[test]
    fn steps_carry_on_from_where_the_last_one_stopped() {
        let mut controls = SimControls::default();
        assert_eq!(controls.stop_at(SimAction::Load, "top_tb", None), Ok(Some(SimTime::ZERO)));
        controls.finished("top_tb", Some(SimTime::ZERO), None);
        assert_eq!(controls.reached("TOP_TB"), Some(Reached::Time(SimTime::ZERO)));

        assert_eq!(controls.stop_at(SimAction::Step, "top_tb", None), Ok(Some(ns(100))));
        controls.finished("top_tb", Some(ns(100)), None);
        controls.run_length = "2 us".to_string();
        assert_eq!(controls.stop_at(SimAction::Step, "top_tb", None), Ok(Some(ns(2100))));

        // Another testbench starts from 0.
        assert_eq!(controls.stop_at(SimAction::Step, "other_tb", None), Ok(Some(ns(2000))));
        // Restart goes back to 0.
        assert_eq!(controls.stop_at(SimAction::Restart, "top_tb", None), Ok(Some(SimTime::ZERO)));
    }

    #[test]
    fn running_to_the_end() {
        let mut controls = SimControls::default();
        assert_eq!(controls.stop_at(SimAction::RunAll, "top_tb", None), Ok(None));
        controls.finished("top_tb", None, None);
        assert_eq!(controls.reached("top_tb"), Some(Reached::End));
        let error = controls.stop_at(SimAction::Step, "top_tb", None).unwrap_err();
        assert!(error.contains("Restart"), "{error}");

        // With a stop_time in project.toml, Run all stops there, and a
        // step past it is the same thing.
        let stop = Some(ns(250));
        controls.reset();
        assert_eq!(controls.stop_at(SimAction::RunAll, "top_tb", stop), Ok(stop));
        controls.finished("top_tb", Some(ns(200)), stop);
        assert_eq!(controls.reached("top_tb"), Some(Reached::Time(ns(200))));
        assert_eq!(controls.stop_at(SimAction::Step, "top_tb", stop), Ok(stop));
        controls.finished("top_tb", stop, stop);
        assert_eq!(controls.reached("top_tb"), Some(Reached::End));
    }

    #[test]
    fn the_run_length_must_be_a_time() {
        let mut controls = SimControls::default();
        for bad in ["", "100", "fast", "0 ns", "1.5 us"] {
            controls.run_length = bad.to_string();
            assert!(controls.run_length().is_none(), "{bad}");
            assert!(controls.stop_at(SimAction::Step, "top_tb", None).is_err(), "{bad}");
        }
        controls.run_length = "15ps".to_string();
        assert_eq!(controls.run_length(), Some(SimTime::from_femtoseconds(15_000)));
    }

    #[test]
    fn descriptions() {
        assert_eq!(describe(SimAction::Load, "top_tb", Some(SimTime::ZERO)), "Load top_tb");
        assert_eq!(describe(SimAction::Step, "top_tb", Some(ns(300))), "Run top_tb to 300 ns");
        assert_eq!(describe(SimAction::RunAll, "top_tb", None), "Run top_tb to the end");
    }
}
