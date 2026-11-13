//! A made-up fleet of scheduled jobs and a fortnight of their runs, the same every time, for the dashboard to show.

/// How a run went, by its index in the dashboard's series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    Changed,
    Failed,
    Stopped,
    Running,
}

impl Outcome {
    pub const ALL: [Outcome; 5] = [
        Outcome::Succeeded,
        Outcome::Changed,
        Outcome::Failed,
        Outcome::Stopped,
        Outcome::Running,
    ];

    pub fn ix(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Succeeded => "Succeeded",
            Outcome::Changed => "Changed",
            Outcome::Failed => "Failed",
            Outcome::Stopped => "Stopped",
            Outcome::Running => "Running",
        }
    }
}

pub struct Job {
    pub name: &'static str,
    /// Hours between runs.
    pub every: u32,
    /// Out of 100, how often a run fails.
    pub flaky: u32,
}

pub const JOBS: [Job; 6] = [
    Job {
        name: "Nightly backup",
        every: 6,
        flaky: 6,
    },
    Job {
        name: "Deploy to staging",
        every: 2,
        flaky: 8,
    },
    Job {
        name: "PR #88 CI",
        every: 1,
        flaky: 22,
    },
    Job {
        name: "AWS case 1234",
        every: 3,
        flaky: 3,
    },
    Job {
        name: "Export the photos",
        every: 8,
        flaky: 10,
    },
    Job {
        name: "Homebrew updates",
        every: 12,
        flaky: 4,
    },
];

/// How many days the fleet has run for, today the last of them.
pub const DAYS: usize = 14;
/// The days' dates, for their labels: a fortnight to Friday 13 November.
pub const DATES: [(&str, u32); DAYS] = [
    ("Sat", 31),
    ("Sun", 1),
    ("Mon", 2),
    ("Tue", 3),
    ("Wed", 4),
    ("Thu", 5),
    ("Fri", 6),
    ("Sat", 7),
    ("Sun", 8),
    ("Mon", 9),
    ("Tue", 10),
    ("Wed", 11),
    ("Thu", 12),
    ("Fri", 13),
];
/// The hour it is today; nothing has run later than this.
pub const NOW: u32 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub id: u32,
    pub job: usize,
    pub day: usize,
    pub hour: u32,
    pub outcome: Outcome,
}

/// Every run of every job, oldest first, numbered from 1 in that order.
pub fn runs() -> Vec<Run> {
    let mut runs = Vec::new();
    let mut seed: u32 = 0x5eed;
    for day in 0..DAYS {
        for hour in 0..24 {
            if day == DAYS - 1 && hour > NOW {
                break;
            }
            for (job, of) in JOBS.iter().enumerate() {
                if hour % of.every != job as u32 % of.every {
                    continue;
                }
                // A small LCG: made-up, but the same on every run of the demo.
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let roll = (seed >> 16) % 100;
                let outcome = if roll < of.flaky {
                    Outcome::Failed
                } else if roll < of.flaky + 12 {
                    Outcome::Changed
                } else if roll < of.flaky + 14 {
                    Outcome::Stopped
                } else {
                    Outcome::Succeeded
                };
                runs.push(Run {
                    id: 0,
                    job,
                    day,
                    hour,
                    outcome,
                });
            }
        }
    }
    // What started in the last hour is still going.
    for run in runs.iter_mut().rev() {
        if run.day == DAYS - 1 && run.hour == NOW {
            run.outcome = Outcome::Running;
        }
    }
    for (at, run) in runs.iter_mut().enumerate() {
        run.id = at as u32 + 1;
    }
    runs
}

impl Run {
    /// When it ran, as `Fri 13 09:00`.
    pub fn when(&self) -> String {
        let (weekday, date) = DATES[self.day];
        format!("{weekday} {date} {:02}:00", self.hour)
    }
}

#[cfg(test)]
mod tests {
    use super::{DAYS, NOW, Outcome, runs};

    #[test]
    fn the_runs_are_the_same_each_time_numbered_in_order_and_none_is_in_the_future() {
        let first = runs();
        assert_eq!(first, runs());
        assert!(first.windows(2).all(|pair| pair[0].id + 1 == pair[1].id));
        assert!(
            first
                .iter()
                .all(|run| run.day < DAYS - 1 || run.hour <= NOW)
        );
        assert!(first.iter().any(|run| run.outcome == Outcome::Running));
        assert!(first.iter().any(|run| run.outcome == Outcome::Failed));
    }
}
