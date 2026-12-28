//! Shiraz: says on the picture how hard keys press the triggers when one of the player's keys has changed that (3.5's LT and RT key strength).
use crate::panels;

fn text(key: &str) -> String {
    darner_core::i18n::lookup(key).unwrap_or(key).to_owned()
}

/// From the start on.
pub(crate) fn tell_of_steps() {
    use darner_input::strength;
    strength::on_step(|lt, rt| {
        let line = text("look.strength.note").replace("{0}", &strength::shown(lt)).replace("{1}", &strength::shown(rt));
        panels::notice(text("look.section.key_strength"), line);
    });
}
