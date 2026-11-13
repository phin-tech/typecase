//! A dashboard of the made-up fleet's runs, in Typecase's charts: a few counts, the last hundred runs as a waffle, a
//! bar for each day, and each job's last runs as a strip. Clicking a run says which it was.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase::charts::{Bar, Bars, ChartCard, Mark, Series, Stat, Strip, Waffle, percent};
use typecase::theme::Appearance;

use crate::fleet::{self, DATES, DAYS, JOBS, Outcome, Run};

pub struct Dashboard {
    runs: Vec<Run>,
    /// The run last clicked, by its id.
    looked_at: Option<u32>,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            runs: fleet::runs(),
            looked_at: None,
        }
    }

    fn series(cx: &App) -> Vec<Series> {
        let theme = cx.theme();
        Outcome::ALL
            .iter()
            .map(|outcome| {
                let color = match outcome {
                    // Quiet, so what changed or failed stands out.
                    Outcome::Succeeded => theme.success.opacity(0.45),
                    Outcome::Changed => theme.success,
                    Outcome::Failed => theme.danger,
                    Outcome::Stopped => theme.muted_foreground.opacity(0.5),
                    Outcome::Running => theme.info,
                };
                Series::new(outcome.name(), color)
            })
            .collect()
    }

    /// A run as a mark, with what it was and a click that says so.
    fn mark(&self, run: &Run, prefix: &str, cx: &Context<Self>) -> Mark {
        let id = run.id;
        Mark::new(
            SharedString::from(format!("{prefix}-{id}")),
            run.outcome.ix(),
        )
        .tooltip(format!(
            "{} · {} · {}",
            JOBS[run.job].name,
            run.when(),
            run.outcome.name()
        ))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.looked_at = Some(id);
            cx.notify();
        }))
    }

    fn count(&self, outcome: Outcome) -> usize {
        self.runs
            .iter()
            .filter(|run| run.outcome == outcome)
            .count()
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let dark = theme.mode.is_dark();
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_lg().child("Fleet"))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!("Every job, the last {DAYS} days")),
            )
            .child(
                Button::new("appearance")
                    .small()
                    .outline()
                    .label(if dark { "Light" } else { "Dark" })
                    .on_click(move |_, _, cx| {
                        let appearance = if dark {
                            Appearance::Light
                        } else {
                            Appearance::Dark
                        };
                        typecase::theme::set_appearance(appearance, cx);
                    }),
            )
    }

    fn stats(&self, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let today = self.runs.iter().filter(|run| run.day == DAYS - 1).count();
        let failed = self.count(Outcome::Failed);
        let good = self.count(Outcome::Succeeded) + self.count(Outcome::Changed);
        let changed = self.count(Outcome::Changed);
        let failing = (0..JOBS.len())
            .filter(|job| {
                self.runs
                    .iter()
                    .rev()
                    .find(|run| run.job == *job && run.outcome != Outcome::Running)
                    .is_some_and(|run| run.outcome == Outcome::Failed)
            })
            .count();
        h_flex()
            .gap_3()
            .child(
                Stat::new("Runs today", today.to_string())
                    .note(format!("{} in {DAYS} days", self.runs.len())),
            )
            .child(
                Stat::new("Succeeded", format!("{}%", percent(good, good + failed)))
                    .note(format!("{failed} failed")),
            )
            .child(
                Stat::new("Changes", changed.to_string())
                    .note(format!("in {DAYS} days"))
                    .tint(theme.success),
            )
            .child(
                Stat::new("Failing now", failing.to_string())
                    .note("jobs whose last run failed")
                    .when(failing > 0, |stat| stat.tint(theme.danger)),
            )
    }

    fn waffle(&self, cx: &Context<Self>) -> ChartCard {
        let newest = self.runs.len().saturating_sub(100);
        ChartCard::new()
            .flex_none()
            .title("The last 100 runs")
            .child(
                Waffle::new(Self::series(cx)).marks(
                    self.runs[newest..]
                        .iter()
                        .map(|run| self.mark(run, "waffle", cx)),
                ),
            )
    }

    fn days(&self, cx: &Context<Self>) -> ChartCard {
        let bars: Vec<Bar> = (0..DAYS)
            .map(|day| {
                let (weekday, date) = DATES[day];
                let counts = Outcome::ALL.map(|outcome| {
                    self.runs
                        .iter()
                        .filter(|run| run.day == day && run.outcome == outcome)
                        .count()
                });
                let said: Vec<String> = Outcome::ALL
                    .iter()
                    .zip(counts)
                    .filter(|(_, count)| *count > 0)
                    .map(|(outcome, count)| format!("{count} {}", outcome.name()))
                    .collect();
                Outcome::ALL
                    .iter()
                    .zip(counts)
                    .fold(
                        Bar::new(SharedString::from(format!("day-{day}")), date.to_string()),
                        |bar, (outcome, count)| bar.count(outcome.ix(), count),
                    )
                    .is_current(day == DAYS - 1)
                    .tooltip(format!("{weekday} {date}\n{}", said.join("\n")))
            })
            .collect();
        let bars = Bars::new(Self::series(cx)).bars(bars);
        ChartCard::new()
            .flex_1()
            .min_w(rems(22.))
            .title("Runs a day")
            .aside(format!("most {}", bars.most()))
            .child(bars)
    }

    fn strips(&self, cx: &Context<Self>) -> ChartCard {
        let theme = cx.theme();
        let rows = JOBS.iter().enumerate().map(|(job, of)| {
            let theirs: Vec<&Run> = self.runs.iter().filter(|run| run.job == job).collect();
            let newest = theirs.len().saturating_sub(24);
            let failed = theirs[newest..]
                .iter()
                .filter(|run| run.outcome == Outcome::Failed)
                .count();
            let finished = theirs[newest..]
                .iter()
                .filter(|run| !matches!(run.outcome, Outcome::Running | Outcome::Stopped))
                .count();
            h_flex()
                .gap_3()
                .px_2()
                .py_1p5()
                .items_center()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().truncate().child(of.name))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(format!("every {}h", of.every)),
                        ),
                )
                .child(
                    Strip::new(Self::series(cx)).marks(
                        theirs[newest..]
                            .iter()
                            .map(|run| self.mark(run, "strip", cx)),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .w(rems(3.))
                        .text_sm()
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(format!("{}%", percent(finished - failed, finished))),
                )
        });
        ChartCard::new()
            .title("Jobs")
            .aside("Last 24 runs · succeeded")
            .child(v_flex().gap_0p5().children(rows))
    }

    /// What the last click was on, with a way to put it away.
    fn looked_at(&self, cx: &Context<Self>) -> Option<Div> {
        let run = self
            .runs
            .iter()
            .find(|run| Some(run.id) == self.looked_at)?;
        let theme = cx.theme();
        Some(
            h_flex()
                .gap_3()
                .items_center()
                .px_4()
                .py_2()
                .rounded(theme.radius_lg)
                .bg(theme.secondary)
                .text_sm()
                .child(div().flex_1().child(format!(
                    "Run {} of {}, {}: {}",
                    run.id,
                    JOBS[run.job].name,
                    run.when(),
                    run.outcome.name()
                )))
                .child(
                    Button::new("put-away")
                        .small()
                        .ghost()
                        .label("Close")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.looked_at = None;
                            cx.notify();
                        })),
                ),
        )
    }
}

impl Default for Dashboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("dashboard")
            .size_full()
            .overflow_y_scroll()
            .p_5()
            .gap_3()
            .font_family(theme.font_family.clone())
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.header(cx))
            .children(self.looked_at(cx))
            .child(self.stats(cx))
            .child(
                // In a narrow window the day bars go under the waffle rather than squeeze beside it.
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .items_start()
                    .child(self.waffle(cx))
                    .child(self.days(cx)),
            )
            .child(self.strips(cx))
    }
}
