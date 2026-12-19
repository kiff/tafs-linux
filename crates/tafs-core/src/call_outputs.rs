//! The call screen's Audio, as the iPhone's `VoiceCallScreen` draws it, for this computer's
//! outputs: the audio server's sinks (PulseAudio's, or PipeWire's through its Pulse server), read
//! with `pactl` in the C locale, so the keys read are the same in every language. Its label is the
//! output in use by the name the system gives it (no direction characters, controls as spaces), or
//! Audio when that shows nothing. A tap does nothing before the outputs are read, says it's the
//! only one with one, and opens the list with more. The output picked that goes away mid-call gives
//! way to the default, and the label follows.

use std::time::Duration;

use crate::words::WordBook;

/// How long the only-output line stays under the buttons, as the iPhone's.
pub const ONLY_ONE_SHOWN: Duration = Duration::from_secs(4);

/// How often the outputs are read again while the call screen is up: a headset plugged in or
/// taken away shows in the list, and a pick that's gone gives way to the default.
pub const READ_EVERY: Duration = Duration::from_secs(2);

/// The audio server's outputs, one block per sink (`pactl list sinks`).
pub const LIST_SINKS: [&str; 3] = ["pactl", "list", "sinks"];

/// The audio server's state, its default sink among it (`pactl info`).
pub const SERVER_INFO: [&str; 2] = ["pactl", "info"];

/// The sink the audio server draws when it has no device: it plays nowhere, so it's never offered.
const NO_DEVICE: &str = "auto_null";

/// One of this computer's outputs: its sink name (what a stream opens on) and the name the system
/// shows for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
}

/// What a tap on the call screen's Audio does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioTap {
    /// Before the call's outputs are read: nothing, as Android's before its audio says.
    Nothing,
    /// One output only: `voice.call.only_output` under the buttons for a moment, read out.
    OnlyOne,
    /// More than one: the list of outputs, the one in use marked.
    List,
}

/// The sinks `pactl list sinks` lists, in its order: each block's `Name` and `Description`, read
/// only at the block's own depth (a property under it is indented further). A block with no name,
/// a name listed twice and the no-device sink are left out.
pub fn sinks(listed: &str) -> Vec<AudioOutput> {
    let mut out: Vec<AudioOutput> = Vec::new();
    let mut block: Option<(Option<String>, String)> = None;
    let close = |block: &mut Option<(Option<String>, String)>, out: &mut Vec<AudioOutput>| {
        if let Some((Some(id), name)) = block.take() {
            if id != NO_DEVICE && !out.iter().any(|o| o.id == id) {
                out.push(AudioOutput { id, name });
            }
        }
    };
    for line in listed.lines() {
        if line.starts_with("Sink #") {
            close(&mut block, &mut out);
            block = Some((None, String::new()));
            continue;
        }
        let Some((id, name)) = block.as_mut() else {
            continue;
        };
        // The block's own fields are one tab in; its properties two.
        let Some(field) = line.strip_prefix('\t').filter(|f| !f.starts_with('\t')) else {
            continue;
        };
        if let Some(v) = field.strip_prefix("Name: ") {
            let v = v.trim();
            if !v.is_empty() {
                *id = Some(v.to_string());
            }
        } else if let Some(v) = field.strip_prefix("Description: ") {
            *name = v.trim().to_string();
        }
    }
    close(&mut block, &mut out);
    out
}

/// The default sink `pactl info` names, none where it names none.
pub fn default_sink(info: &str) -> Option<String> {
    info.lines()
        .find_map(|l| l.strip_prefix("Default Sink: "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// An output's name as drawn: the system's name made visible and trimmed; empty when nothing shows.
pub fn shown(output: Option<&AudioOutput>) -> String {
    output
        .map(|o| crate::held::visible(&o.name).trim().to_string())
        .unwrap_or_default()
}

/// The output in use: the one picked while it's still there, else the default while it's there,
/// else the first; none with no outputs.
pub fn current<'a>(
    outputs: &'a [AudioOutput],
    picked: Option<&str>,
    default: Option<&str>,
) -> Option<&'a AudioOutput> {
    let by = |id: Option<&str>| id.and_then(|id| outputs.iter().find(|o| o.id == id));
    by(picked)
        .or_else(|| by(default))
        .or_else(|| outputs.first())
}

/// Whether the pick still stands: false once the output picked is gone, so the call goes back to
/// the default.
pub fn pick_stands(outputs: &[AudioOutput], picked: Option<&str>) -> bool {
    picked.is_some_and(|id| outputs.iter().any(|o| o.id == id))
}

/// Audio's label: the output in use by name, else the app's word for Audio.
pub fn label(w: &WordBook, current: Option<&AudioOutput>) -> String {
    match shown(current) {
        name if !name.is_empty() => name,
        _ => w.line("voice.call.audio").unwrap_or_default(),
    }
}

/// A tap on Audio: nothing before the outputs are read; one output says so; more open the list.
pub fn on_tap(outputs: &[AudioOutput]) -> AudioTap {
    match outputs.len() {
        0 => AudioTap::Nothing,
        1 => AudioTap::OnlyOne,
        _ => AudioTap::List,
    }
}

/// The line a tap with one output shows, naming it as Audio's label does.
pub fn only_one_line(w: &WordBook, current: Option<&AudioOutput>) -> String {
    w.get("voice.call.only_output", &[("output", &label(w, current))])
        .unwrap_or_default()
}

/// The list's rows, in the system's order: each output, its drawn name (Audio for one with none)
/// and whether it's in use.
pub fn rows(
    w: &WordBook,
    outputs: &[AudioOutput],
    current: Option<&AudioOutput>,
) -> Vec<(AudioOutput, String, bool)> {
    outputs
        .iter()
        .map(|o| {
            let in_use = current.is_some_and(|c| c.id == o.id);
            (o.clone(), label(w, Some(o)), in_use)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn out(id: &str, name: &str) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: name.into(),
        }
    }

    const LISTED: &str = "Sink #47
\tState: SUSPENDED
\tName: alsa_output.pci-0000_00_1f.3.analog-stereo
\tDescription: Built-in Audio Analog Stereo
\tDriver: PipeWire
\tProperties:
\t\tdevice.description = \"Built-in Audio\"
\t\tnode.name = \"alsa_output.pci-0000_00_1f.3.analog-stereo\"

Sink #52
\tState: RUNNING
\tName: bluez_output.00_1B_66_AA_BB_CC.1
\tDescription: Headset Pro
\tProperties:
\t\tName: not this one

Sink #53
\tName: auto_null
\tDescription: Dummy Output

Sink #54
\tState: IDLE
\tDescription: No name
";

    /// Each sink's own name and description, in order; properties under it, the no-device sink
    /// and a block with no name are left out.
    #[test]
    fn the_sinks_are_read_at_their_own_depth() {
        assert_eq!(
            sinks(LISTED),
            vec![
                out(
                    "alsa_output.pci-0000_00_1f.3.analog-stereo",
                    "Built-in Audio Analog Stereo"
                ),
                out("bluez_output.00_1B_66_AA_BB_CC.1", "Headset Pro"),
            ]
        );
        assert!(sinks("").is_empty());
        assert!(sinks("Failure: Connection refused\n").is_empty());
        // A name listed twice is offered once.
        let twice = "Sink #1\n\tName: a\n\tDescription: A\nSink #2\n\tName: a\n\tDescription: B\n";
        assert_eq!(sinks(twice), vec![out("a", "A")]);
    }

    #[test]
    fn the_default_is_the_one_pactl_info_names() {
        let info = "Server String: /run/user/1000/pulse/native\nDefault Sink: bluez_output.x.1\nDefault Source: alsa_input.y\n";
        assert_eq!(default_sink(info).as_deref(), Some("bluez_output.x.1"));
        assert_eq!(default_sink("Default Sink: \n"), None);
        assert_eq!(default_sink(""), None);
    }

    /// The pick while it's there, else the default, else the first; none with no outputs.
    #[test]
    fn the_output_in_use() {
        let all = [out("a", "Speakers"), out("b", "Headset")];
        assert_eq!(current(&all, Some("b"), Some("a")).unwrap().id, "b");
        assert_eq!(current(&all, Some("gone"), Some("a")).unwrap().id, "a");
        assert_eq!(current(&all, None, Some("b")).unwrap().id, "b");
        assert_eq!(current(&all, None, Some("gone")).unwrap().id, "a");
        assert_eq!(current(&all, None, None).unwrap().id, "a");
        assert!(current(&[], Some("a"), Some("a")).is_none());
    }

    #[test]
    fn a_pick_that_s_gone_no_longer_stands() {
        let all = [out("a", "Speakers"), out("b", "Headset")];
        assert!(pick_stands(&all, Some("b")));
        assert!(!pick_stands(&all, Some("c")));
        assert!(!pick_stands(&all, None));
        assert!(!pick_stands(&[], Some("b")));
    }

    /// Audio is named for the output in use, drawn visible, and is Audio when that shows nothing.
    #[test]
    fn the_label_is_the_output_s_drawn_name_or_audio() {
        let w = en();
        assert_eq!(label(&w, Some(&out("a", "Headset Pro"))), "Headset Pro");
        assert_eq!(
            label(&w, Some(&out("a", "\u{202E}Head\nset \u{200F}"))),
            "Head set"
        );
        assert_eq!(label(&w, Some(&out("a", " \u{2066}\u{2069} "))), "Audio");
        assert_eq!(label(&w, None), "Audio");
    }

    #[test]
    fn nothing_before_the_outputs_one_says_it_s_the_only_one_more_open_the_list() {
        let w = en();
        let (a, b) = (out("a", "Speakers"), out("b", "Headset"));
        assert_eq!(on_tap(&[]), AudioTap::Nothing);
        assert_eq!(on_tap(std::slice::from_ref(&a)), AudioTap::OnlyOne);
        assert_eq!(on_tap(&[a.clone(), b]), AudioTap::List);
        assert_eq!(
            only_one_line(&w, Some(&a)),
            w.get("voice.call.only_output", &[("output", "Speakers")])
                .unwrap()
        );
        assert!(only_one_line(&w, Some(&a)).starts_with("Speakers "));
        assert!(only_one_line(&w, None).starts_with("Audio "));
    }

    /// The list's rows in the system's order, each by its drawn name, the one in use marked.
    #[test]
    fn the_list_marks_the_one_in_use() {
        let w = en();
        let all = [out("a", "Speakers"), out("b", ""), out("c", "Headset")];
        let rows = rows(&w, &all, current(&all, Some("c"), None));
        let drawn: Vec<(&str, &str, bool)> = rows
            .iter()
            .map(|(o, n, u)| (o.id.as_str(), n.as_str(), *u))
            .collect();
        assert_eq!(
            drawn,
            vec![
                ("a", "Speakers", false),
                ("b", "Audio", false),
                ("c", "Headset", true)
            ]
        );
    }

    #[test]
    fn the_commands_read_the_server_s_outputs() {
        assert_eq!(LIST_SINKS, ["pactl", "list", "sinks"]);
        assert_eq!(SERVER_INFO, ["pactl", "info"]);
        assert_eq!(ONLY_ONE_SHOWN, Duration::from_secs(4));
    }
}
