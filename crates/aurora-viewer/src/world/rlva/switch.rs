// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/llstartup.cpp, newview/llstartup.h
//     Copyright (C) 2010, Linden Research, Inc.
//     originally LGPL 2.1 only
//   newview/rlvcommon.cpp
//     Copyright (c) 2009-2020, Kitty Barnett
//     originally LGPL 2.1
//   newview/rlvhandler.cpp, newview/rlvhandler.h
//     Copyright (c) 2009-2018, Kitty Barnett
//     originally LGPL 2.1
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! RLVa's global switch: whether RLVa runs in this start of the viewer,
//! apart from the saved preference. Port of RlvHandler::setEnabled and
//! canEnable (indra/newview/rlvhandler.cpp), its call at
//! STATE_LOGIN_CLEANUP (LLStartUp::idle_startup, indra/newview/llstartup.cpp)
//! and RlvSettings::onChangedSettingMain (indra/newview/rlvcommon.cpp),
//! originally LGPL 2.1, Kitty Barnett.
//!
//! Personal custom-build policy: the preference takes effect immediately in
//! a session, unlike the Legacy Viewer's restart-only switch. Stopping uses
//! the existing runtime cleanup; starting accepts new commands without
//! replaying restrictions or actions discarded while off.

/// Feedback after a live preference change; the login screen stays quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// "RLVa has been enabled (no restart required)".
    EnabledNow,
    /// "RLVa has been disabled (no restart required)".
    DisabledNow,
}

impl Notice {
    pub fn text(self) -> &'static str {
        match self {
            Self::EnabledNow => aurora_i18n::tr!("rlva-toggle-enabled-live"),
            Self::DisabledNow => aurora_i18n::tr!("rlva-toggle-disabled-live"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Switch {
    running: bool,
    /// The preference as last seen, to show the alert once per change.
    seen: bool,
    /// `can_enable` of the last frame: its end is a login starting.
    could_enable: bool,
}

impl Switch {
    /// The start of the viewer, on the login screen: RLVa does not run yet.
    pub fn new(saved: bool) -> Self {
        Self {
            running: false,
            seen: saved,
            could_enable: true,
        }
    }

    /// RlvHandler::isEnabled.
    pub fn running(&self) -> bool {
        self.running
    }

    /// A login starts (STATE_LOGIN_CLEANUP), using the current preference.
    pub fn login_starts(&mut self, saved: bool) {
        self.running = saved;
    }

    /// Apply a preference change once. Before the first login, enabling only
    /// saves the choice; inside a session it starts or stops RLVa at once.
    pub fn follow(&mut self, saved: bool, can_enable: bool) -> Option<Notice> {
        if self.could_enable && !can_enable {
            self.login_starts(saved);
        }
        self.could_enable = can_enable;
        if saved == self.seen {
            return None;
        }
        self.seen = saved;
        if !can_enable || !saved {
            self.running = saved;
        }
        Some(if saved { Notice::EnabledNow } else { Notice::DisabledNow })
    }

    /// A demo scenario starts or stops RLVa in the session, with the
    /// preference set to match, without saving the human's settings.
    pub fn demo_set(&mut self, on: bool) {
        self.running = on;
        self.seen = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rlva_starts_when_a_login_starts_with_the_preference_on() {
        let mut on = Switch::new(true);
        assert!(!on.running(), "the login screen: RLVa has not started");
        assert_eq!(on.follow(true, true), None);
        assert!(!on.running());
        // the login button pressed
        assert_eq!(on.follow(true, false), None);
        assert!(on.running());

        let mut off = Switch::new(false);
        assert_eq!(off.follow(false, false), None);
        assert!(!off.running());
    }

    #[test]
    fn the_login_screen_follows_the_preference_both_ways() {
        let mut switch = Switch::new(true);
        assert_eq!(switch.follow(false, true), Some(Notice::DisabledNow));
        assert!(!switch.running());
        assert_eq!(switch.follow(true, true), Some(Notice::EnabledNow));
        assert_eq!(switch.follow(false, true), Some(Notice::DisabledNow));
        // the login runs without RLVa
        switch.follow(false, false);
        assert!(!switch.running());
    }

    #[test]
    fn turning_rlva_off_stops_it_in_the_same_session() {
        let mut switch = Switch::new(true);
        switch.follow(true, false);
        assert!(switch.running());
        assert_eq!(switch.follow(false, false), Some(Notice::DisabledNow));
        assert!(!switch.running());
        // once per change
        assert_eq!(switch.follow(false, false), None);
        // A logout does not undo the choice.
        assert_eq!(switch.follow(false, true), None);
        assert!(!switch.running());
        assert_eq!(switch.follow(true, true), Some(Notice::EnabledNow));
        assert!(!switch.running(), "before login, only the preference changes");
        switch.follow(true, false);
        assert!(switch.running());
    }

    #[test]
    fn turning_rlva_on_starts_it_in_the_same_session() {
        let mut switch = Switch::new(false);
        switch.follow(false, false);
        assert_eq!(switch.follow(true, false), Some(Notice::EnabledNow));
        assert!(switch.running());
        assert_eq!(switch.follow(true, false), None, "no repeated notice or reset");
        for _ in 0..3 {
            assert_eq!(switch.follow(false, false), Some(Notice::DisabledNow));
            assert!(!switch.running());
            assert_eq!(switch.follow(true, false), Some(Notice::EnabledNow));
            assert!(switch.running());
        }
    }

    #[test]
    fn a_demo_sets_the_state_without_an_alert() {
        let mut switch = Switch::new(false);
        switch.follow(false, false);
        switch.demo_set(true);
        assert!(switch.running());
        assert_eq!(switch.follow(true, false), None);
        switch.demo_set(false);
        assert!(!switch.running());
        assert_eq!(switch.follow(false, false), None);
    }
}
