//! The setup checklist on Home: the one-time steps before the first real run, each ticked
//! off once it's done.

use crate::cutpaths::Correction;
use crate::settings::Settings;

/// Whether the app has found a printer or the cutter.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Looking,
    /// Its name.
    Yes(String),
    No,
    /// What went wrong, in a sentence.
    Failed(String),
}

/// One step of the checklist.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub title: &'static str,
    pub detail: String,
    pub done: bool,
    /// A button for the step: its label, its command, and whether it can run now.
    pub action: Option<(&'static str, &'static str, bool)>,
}

/// The checklist, from the settings and what's connected now.
pub fn steps(s: &Settings, printer: &Found, cutter: &Found, cutting: bool) -> Vec<Step> {
    let printer_found = matches!(printer, Found::Yes(_));
    let cutter_found = matches!(cutter, Found::Yes(_));
    let look_again = |command| Some(("Look again", command, true));
    let (detail, action) = match printer {
        Found::Looking => ("Looking for printers.".to_owned(), None),
        Found::Yes(name) => (format!("Cards print on {name}."), None),
        Found::No => ("Add your Epson in the system's printer settings, then look again.".to_owned(), look_again("print.refresh")),
        Found::Failed(e) => (e.clone(), look_again("print.refresh")),
    };
    let printer_step = Step { title: "Set up the printer", detail, done: printer_found, action };
    let (detail, action) = match cutter {
        Found::Yes(name) => (format!("Found the {name}."), None),
        _ if s.setup.cutter_found => ("Found before. Switch it on, and connect it or keep it paired, to cut.".to_owned(), None),
        Found::Looking => ("Looking for the cutter.".to_owned(), None),
        Found::No => (
            "Switch the Cameo on, and connect it with its USB cable or pair it in your system's Bluetooth settings.".to_owned(),
            look_again("cut.refresh"),
        ),
        Found::Failed(e) => (e.clone(), look_again("cut.refresh")),
    };
    let cutter_step = Step { title: "Connect the cutter", detail, done: cutter_found || s.setup.cutter_found, action };
    let backs = &s.print.backs;
    let papers = || std::iter::once(&s.print.paper).chain(&s.print.papers);
    vec![
        printer_step,
        cutter_step,
        Step {
            title: "Try a test cut",
            detail: "Cut one card outline on plain paper on the mat, to try the blade and force before cutting cards.".into(),
            done: s.setup.test_cut,
            action: Some(("Test cut", "cut.test", cutter_found && !cutting)),
        },
        Step {
            title: "Calibrate the cutter",
            detail: "Print the calibration sheet and cut it, then enter its readings under Calibration in a project's Cut panel, \
                     so cuts land where your printer puts the marks."
                .into(),
            done: s.setup.calibrated || s.cut.correction() != Correction::default(),
            action: Some(("Print sheet", "cut.calibration_print", printer_found)),
        },
        Step {
            title: "Line up the backs",
            detail: "For card backs and double-faced cards: print the back alignment test on both sides, \
                     then enter its readings under Back alignment in a project's Print panel."
                .into(),
            done: s.setup.backs_aligned || backs.nudge_x_mm != 0.0 || backs.nudge_y_mm != 0.0,
            action: Some(("Print test", "print.back_test_front", printer_found)),
        },
        Step {
            title: "Check the colour",
            detail: "Print a colour test from a project's Print panel and pick the closest to real cards, \
                     or measure the colour with a scanner."
                .into(),
            done: s.setup.color_checked || papers().any(|p| p.color.measured.is_some() || !p.color.sliders_at_zero()),
            action: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(steps: &[Step]) -> Vec<bool> {
        steps.iter().map(|s| s.done).collect()
    }

    #[test]
    fn steps_tick_off_as_they_are_done() {
        let mut s = Settings::default();
        let fresh = steps(&s, &Found::No, &Found::No, false);
        assert_eq!(done(&fresh), [false; 6]);
        // Nothing to cut with yet, so no test cut.
        assert_eq!(fresh[2].action, Some(("Test cut", "cut.test", false)));
        assert_eq!(fresh[0].action, Some(("Look again", "print.refresh", true)));

        let found = steps(&s, &Found::Yes("ET2980".into()), &Found::Yes("Cameo 5".into()), false);
        assert_eq!(done(&found), [true, true, false, false, false, false]);
        assert_eq!(found[0].detail, "Cards print on ET2980.");
        assert_eq!(found[2].action, Some(("Test cut", "cut.test", true)));
        assert_eq!(steps(&s, &Found::No, &Found::Yes("Cameo 5".into()), true)[2].action, Some(("Test cut", "cut.test", false)));

        // The cutter stays ticked once it's been found, connected now or not.
        s.setup.cutter_found = true;
        s.setup.test_cut = true;
        // A calibration, a nudge or a colour change made before the checklist counts too.
        s.cut.offset_x_mm = 0.3;
        s.print.backs.nudge_y_mm = -0.25;
        s.print.paper.color.brightness = 5;
        assert_eq!(done(&steps(&s, &Found::No, &Found::No, false)), [false, true, true, true, true, true]);
    }
}
