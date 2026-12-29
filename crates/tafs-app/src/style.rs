//! The iPad's look as GTK CSS: `Theme.swift`'s colours, light and dark, and the shared
//! components' shapes (`Components.swift`: `Panel`, `PrimaryLook`, `OutlineLook`, `Eyebrow`,
//! `TafAvatar`). The appearance follows the desktop's setting, or `--theme`.

use gtk::prelude::*;
use tafs_core::theme::{taf_color, Tone, BRAND, PALETTE, TAF_COLORS};

/// The colours as `@define-color`, for one appearance.
fn colours(dark: bool) -> String {
    let mut out = String::new();
    for Tone {
        name,
        light,
        dark: d,
    } in PALETTE
    {
        let c = if dark { d } else { light };
        out.push_str(&format!("@define-color tafs_{name} {};\n", c.css()));
    }
    // The selected sidebar row: the system list's grey fill (iOS `systemFill` light, `secondarySystemFill` dark).
    out.push_str(if dark {
        "@define-color tafs_selected rgba(120, 120, 128, 0.32);\n"
    } else {
        "@define-color tafs_selected rgba(120, 120, 128, 0.16);\n"
    });
    out
}

const SHAPES: &str = r#"
window, .tafs-ground { background-color: @tafs_background; color: @tafs_ink; }
.tafs-raised { background-color: @tafs_raised; }
.tafs-ink { color: @tafs_ink; }
.tafs-soft { color: @tafs_soft; }
.tafs-dim { color: @tafs_dim; }
.tafs-no { color: @tafs_no; }
.tafs-amber-text { color: @tafs_amber_text; }
.tafs-amber { color: @tafs_amber; }

/* Eyebrow: capitals, monospaced 12, tracked 0.7. */
.tafs-eyebrow { font-family: monospace; font-size: 12px; letter-spacing: 0.7px; color: @tafs_dim; }
/* Hangul, kana, Han, Arabic, Devanagari, Bengali, Thai, Lao and Khmer: the plain face, no spacing (`Eyebrow.ideographic`). */
.tafs-eyebrow.ideographic, .tafs-day.ideographic, .tafs-env-pill.ideographic, .tafs-mono.ideographic { font-family: inherit; letter-spacing: 0; }
.tafs-eyebrow.amber { color: @tafs_amber; }
.tafs-eyebrow.tafs-no { color: @tafs_no; }
.tafs-eyebrow.tafs-amber-text { color: @tafs_amber_text; }

/* Panel: the panel colour, a 1-point edge, corners of 18, padding 16. */
.tafs-panel { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 18px; padding: 16px; }
.tafs-panel.amber-edge { border-color: alpha(@tafs_amber, 0.4); }
.tafs-panel.no-edge { border-color: alpha(@tafs_no, 0.45); }

/* VersionsPanel's tags: "Live now" on the green, "Trying" and "not live" on the amber, white 11
   bold in a capsule. TrialScreen's bar on the amber at 8%. */
.tafs-version-tag { color: white; font-size: 11px; font-weight: 700; padding: 2px 7px; border-radius: 999px; }
.tafs-version-tag.ok { background-color: @tafs_ok; }
.tafs-version-tag.amber { background-color: @tafs_amber; }
.tafs-trial-bar { background-color: alpha(@tafs_amber, 0.08); border-radius: 12px; padding: 10px 16px; }

/* AttachViews: FileIcon, 36 on a soft square with corners of 8; FileChip in the tray and
   MessageFiles in the thread, on the panel colour, edged in the line colour, corners of 12. */
.tafs-file-icon { min-width: 36px; min-height: 36px; border-radius: 8px; background-color: alpha(@tafs_line, 0.4); }
.tafs-file-chip { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 12px; padding: 6px 2px 6px 6px; }
button.tafs-photo { padding: 0; min-height: 0; min-width: 0; border: 1px solid @tafs_line; border-radius: 12px; background-color: @tafs_panel; background-image: none; box-shadow: none; }
.tafs-photo-acts { margin: 6px; opacity: 0; }
.tafs-photo-cell:hover .tafs-photo-acts, .tafs-photo-cell:focus-within .tafs-photo-acts { opacity: 1; }
.tafs-photo-act, .tafs-photo-act > button { background-color: rgba(20,20,22,0.78); background-image: none; color: #ffffff; border: none; border-radius: 10px; box-shadow: none; min-height: 30px; min-width: 30px; padding: 0 6px; }
.tafs-photo-act.round { border-radius: 999px; min-height: 38px; min-width: 38px; }
.tafs-photo-open { background-color: rgba(16,16,18,0.82); }
.tafs-photo-open scrolledwindow, .tafs-photo-open viewport { background: none; }
.tafs-photo-choices { background-color: #2c2c2e; border-radius: 12px; padding: 5px; }
.tafs-photo-choices button { background: none; border: none; box-shadow: none; color: #ffffff; min-height: 32px; padding: 0 14px; border-radius: 8px; font-weight: 400; }
.tafs-photo-choices button:hover { background-color: rgba(255,255,255,0.12); }
.tafs-photo-choices button:checked { background-color: #3a6fd8; font-weight: 600; }
.tafs-photo-said { color: #f2f2f4; }
button.tafs-message-file { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 12px; padding: 6px 12px 6px 6px; box-shadow: none; }

/* PrimaryLook: the brand sweep, white 16 semibold, 54 high, corners of 16. */
button.tafs-primary {
  background-image: linear-gradient(135deg, BRAND0, BRAND1, BRAND2);
  color: @tafs_amber_ink; font-size: 16px; font-weight: 600;
  min-height: 54px; border-radius: 16px; padding: 0 18px; border: none; box-shadow: none;
}
button.tafs-primary:hover { background-image: linear-gradient(135deg, BRAND0, BRAND1, BRAND2); }
button.tafs-primary:active { opacity: 0.8; }
button.tafs-primary:disabled { background-image: none; background-color: alpha(@tafs_dim, 0.22); color: @tafs_soft; }

/* OutlineLook: ink 15 medium, 48 high with its edge (46 inside a 1 px edge, no padding above or
   below), corners of 14, its edge the ink at 40%. */
button.tafs-outline {
  background: none; color: @tafs_ink; font-size: 15px; font-weight: 500;
  min-height: 46px; padding: 0 12px; border-radius: 14px; border: 1px solid alpha(@tafs_ink, 0.4); box-shadow: none;
}
button.tafs-outline:hover { background-color: alpha(@tafs_ink, 0.04); }
button.tafs-outline:active { background-color: alpha(@tafs_ink, 0.08); }
/* OutlineButtonStyle(color: Theme.no): a halt's button, its words and edge in red. */
button.tafs-outline.tafs-no { color: @tafs_no; border-color: alpha(@tafs_no, 0.5); }
/* OutlineButtonStyle(color: Theme.soft) and (color: Theme.amberText): Set aside, Set all aside. */
button.tafs-outline.tafs-soft { color: @tafs_soft; border-color: alpha(@tafs_soft, 0.4); }
button.tafs-outline.tafs-amber-text { color: @tafs_amber_text; border-color: alpha(@tafs_amber_text, 0.4); }
button.tafs-outline:disabled { opacity: 0.4; }

button.tafs-link { background: none; box-shadow: none; border: none; color: @tafs_amber_text; font-size: 13px; font-weight: 600; padding: 2px 4px; min-height: 0; }

/* The sidebar: the raised colour, rows 15 semibold in the ink, the chosen row a rounded grey fill. */
.tafs-sidebar { background-color: @tafs_raised; }
.tafs-sidebar list { background: none; }
.tafs-sidebar row { border-radius: 10px; padding: 0 12px; margin: 0 12px; background: none; color: @tafs_ink; outline: none; }
.tafs-sidebar row:hover { background-color: alpha(@tafs_ink, 0.04); }
.tafs-sidebar row:selected, .tafs-sidebar row:selected:hover { background-color: @tafs_selected; color: @tafs_ink; }
.tafs-sidebar row.header, .tafs-sidebar row.header:hover,
.tafs-sidebar row.brand-row, .tafs-sidebar row.brand-row:hover, .tafs-sidebar row.brand-row:selected { background: none; }
.tafs-sidebar .row-title { font-size: 15px; font-weight: 600; color: @tafs_ink; }
.tafs-sidebar .row-badge { font-size: 15px; color: @tafs_dim; }
.tafs-sidebar .held-title { font-size: 14px; font-weight: 600; color: @tafs_ink; }
.tafs-sidebar .held-line { font-size: 12px; color: @tafs_soft; }
.tafs-sidebar .taf-now { font-size: 13px; color: @tafs_dim; }
.tafs-sidebar .taf-now.amber { color: @tafs_amber_text; }
.tafs-sidebar .taf-now.no { color: @tafs_no; }
.tafs-sidebar .brand { font-size: 22px; font-weight: 700; color: @tafs_ink; }
.tafs-dot { background-color: @tafs_amber; border-radius: 4px; min-width: 8px; min-height: 8px; }
/* Over a thread (`NeedsYouPill`, ↓): the pill on the panel in a capsule edged in the amber at 60%,
   and ↓ a 38 circle on the panel, edged in the line, its dot the amber, both with a soft shadow. */
button.tafs-needs-pill { background-color: @tafs_panel; border: 1px solid alpha(@tafs_amber, 0.6); border-radius: 999px;
  padding: 10px 14px; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.12); }
button.tafs-jump { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 999px;
  min-width: 38px; min-height: 38px; padding: 0; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.12); }
.tafs-jump-dot { background-color: @tafs_amber; border-radius: 999px; min-width: 10px; min-height: 10px; }
/* What a conversation on a taf is about (`startSwitch`): a capsule on the panel, edged in the line;
   its choices 14 semibold in Coach's blue, the chosen one on it in the fill's colour. An
   improvement's first messages on the panel, corners of 14, edged in the line. */
.tafs-start-switch { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 999px; padding: 3px; }
button.tafs-start-choice { background: none; box-shadow: none; border: none; border-radius: 999px; padding: 8px 14px;
  min-height: 0; color: @tafs_coach; font-size: 14px; font-weight: 600; }
button.tafs-start-choice.selected { background-color: @tafs_coach; color: @tafs_on_fill; }
button.tafs-example { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 14px; padding: 12px 14px; box-shadow: none; }
button.tafs-unreachable-status { padding: 0 2px; min-height: 0; font-size: 12px; font-weight: 600; }

/* Coach: the ink button, the dark ground's colour on it, 44 high, corners of 14. */
button.tafs-coach { background-color: @tafs_ink; background-image: none; color: @tafs_on_fill; font-size: 15px; font-weight: 600;
  min-height: 44px; padding: 0 12px; border-radius: 14px; border: none; box-shadow: none; }
button.tafs-coach:hover { background-color: alpha(@tafs_ink, 0.92); }
button.tafs-coach.driving { background-color: @tafs_amber; }
button.tafs-account { background: none; box-shadow: none; border: none; padding: 0; min-height: 44px; }
button.tafs-account:hover { background-color: alpha(@tafs_ink, 0.04); }
.tafs-account .account-title { font-size: 14px; font-weight: 600; color: @tafs_ink; }
.tafs-account .account-label { font-size: 12px; color: @tafs_dim; }
.tafs-account image { color: @tafs_soft; }
.tafs-account image.open { color: @tafs_amber_text; }

/* Coach (`SetupChatView`): its own wash; the owner's words on the brand sweep, corners of 18; cards'
   edges in their state's colour; an answered card's line on the raised colour at 60%. */
.tafs-coach-wash { background-color: @tafs_coach_wash; }
/* "Taking shape" beside the conversation: Coach mode's blue a shade deeper; the Card on the panel,
   corners of 14, its edge dashed until KIFF confirms it, then the ok colour. */
.tafs-coach-panel { background-color: @tafs_coach_panel; }
/* Coach mode over the app: a light shade over what's behind, the panel's shadow on its left,
   and its edge's handle, a capsule in the dim colour at 50%. */
.tafs-scrim { background-color: rgba(0, 0, 0, 0.12); }
.tafs-coach-mode { box-shadow: -4px 0 24px rgba(0, 0, 0, 0.18); }
.tafs-step-dot { background-color: @tafs_dim; border-radius: 999px; min-width: 5px; min-height: 5px; }
.tafs-handle { background-color: alpha(@tafs_dim, 0.5); border-radius: 999px; }
/* Coach's tools still to give, one line above the conversation (`CoachToolsRow`). */
button.tafs-tools-row { background: none; border: none; box-shadow: none; border-radius: 0; padding: 0 16px; min-height: 44px; }
button.tafs-tools-row:hover { background-color: alpha(@tafs_ink, 0.04); }
.tafs-shape-card { background-color: @tafs_panel; border: 1px dashed alpha(@tafs_ink, 0.25); border-radius: 14px; padding: 14px; }
.tafs-shape-card.confirmed { border: 1px solid @tafs_ok; }
.tafs-coach-text { color: @tafs_coach; }
.tafs-coach-title { border-bottom: 1px solid @tafs_line; }
.tafs-owner-bubble { background-image: linear-gradient(135deg, BRAND0, BRAND1, BRAND2); color: white; border-radius: 18px; padding: 10px 14px; }
.tafs-owner-bubble.steered { opacity: 0.8; }
.tafs-panel.edge-amber { border-color: @tafs_amber; }
.tafs-panel.edge-ok { border-color: @tafs_ok; }
.tafs-panel.edge-no { border-color: @tafs_no; }
.tafs-panel.edge-ink { border-color: @tafs_ink; }
.tafs-eyebrow.ok { color: @tafs_ok; }
.tafs-outcome { background-color: alpha(@tafs_raised, 0.6); border-radius: 12px; padding: 10px 12px; }
button.tafs-outcome-button { background: none; border: none; box-shadow: none; padding: 0; min-height: 0; }
button.tafs-outcome-button:hover .tafs-outcome { background-color: @tafs_raised; }
.tafs-notice { border-radius: 14px; padding: 12px; background-color: alpha(@tafs_soft, 0.10); }
.tafs-notice.no { background-color: alpha(@tafs_no, 0.10); }
/* A product of a products item (the product-cards mockup, frame 2): a light card of its own, its picture rounded. */
.tafs-product { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 14px; padding: 10px 12px; }
.tafs-product picture { border-radius: 8px; }
.tafs-notice.amber { background-color: alpha(@tafs_amber, 0.10); }
.tafs-notice.ok { background-color: alpha(@tafs_ok, 0.10); }
.tafs-away { background-color: @tafs_raised; border-radius: 14px; padding: 12px; }
.tafs-card-words { background-color: @tafs_raised; border-radius: 12px; padding: 12px; }
/* A card's answers, side by side at one height, and the panel that takes their place once the phone is asked. */
.tafs-answers button.tafs-primary { min-height: 48px; border-radius: 14px; padding: 0 28px; }
.tafs-answers button.tafs-outline { min-height: 46px; padding: 0 22px; }
.tafs-ask-panel { border-radius: 14px; padding: 9px 16px; min-height: 48px; background-color: alpha(@tafs_coach, 0.12); border: 1px solid alpha(@tafs_coach, 0.4); }
.tafs-ask-panel image { color: @tafs_coach; }
.tafs-ask-panel button.tafs-coach-link { min-height: 44px; padding: 0 8px; margin: -4px -8px -4px 0; }
.tafs-ask-panel.approved { background-color: alpha(@tafs_ok, 0.12); border-color: alpha(@tafs_ok, 0.45); }
.tafs-ask-panel.approved image { color: @tafs_ok; }
.tafs-ask-panel.ended { background-color: alpha(@tafs_amber, 0.12); border-color: alpha(@tafs_amber, 0.45); }
button.tafs-capsule { background-color: @tafs_panel; background-image: none; color: @tafs_ink; border: 1px solid alpha(@tafs_ink, 0.18);
  border-radius: 999px; padding: 9px 14px; min-height: 0; box-shadow: none; font-size: 14px; font-weight: 400; }
button.tafs-choice { background-color: @tafs_panel; background-image: none; color: @tafs_ink; border: 1px solid alpha(@tafs_ink, 0.18);
  border-radius: 22px; padding: 10px 16px; min-height: 24px; box-shadow: none; }
button.tafs-capsule:disabled, button.tafs-choice:disabled { opacity: 0.45; }
button.tafs-coach-link { background: none; border: none; box-shadow: none; color: @tafs_coach; font-size: 15px; font-weight: 600; padding: 0; min-height: 0; }
button.tafs-coach-link:disabled { opacity: 0.45; }
button.tafs-work { background: none; border: none; box-shadow: none; padding: 0; min-height: 0; color: @tafs_dim; font-size: 13px; }
.tafs-step-list { border-left: 1px solid @tafs_line; padding-left: 6px; margin-left: 4px; }
.tafs-plan-mark { border-radius: 999px; min-width: 18px; min-height: 18px; }
.tafs-plan-mark.done { background-color: @tafs_ok; color: @tafs_on_fill; }
.tafs-plan-mark.failed { background-color: @tafs_no; color: @tafs_on_fill; }
.tafs-plan-mark.active { border: 2.5px solid @tafs_amber; min-width: 13px; min-height: 13px; }
.tafs-plan-mark.pending { border: 1.5px solid alpha(@tafs_ink, 0.25); min-width: 15px; min-height: 15px; }
.tafs-typing { background-color: @tafs_dim; border-radius: 999px; min-width: 7px; min-height: 7px; }
/* A choice picked: the coach colour, the words on it semibold (`QuestionsCard.choice`). */
button.tafs-choice.on { background-color: @tafs_coach; border-color: @tafs_coach; color: @tafs_on_fill; }
button.tafs-choice.on:focus-visible, button.tafs-send:focus-visible, button.tafs-stop:focus-visible { outline: 2px solid @tafs_ink; outline-offset: 2px; }
button.tafs-choice .detail { opacity: 0.8; }
button.tafs-coach-link.small { font-size: 13px; }
button.tafs-coach-link:hover { opacity: 0.8; }
entry.tafs-own-answer { background-color: @tafs_panel; border: 1px solid @tafs_coach; border-radius: 12px;
  padding: 6px 14px; min-height: 32px; font-size: 15px; color: @tafs_ink; box-shadow: none; outline: none; }
/* A message not sent, or held to go later: its bubble at 60%. */
.tafs-unsent .tafs-owner-bubble { opacity: 0.6; }
.tafs-kept-files { border: 1px dashed @tafs_soft; border-radius: 18px; padding: 10px; background-color: @tafs_panel; }
.tafs-waits .tafs-owner-bubble { background-image: none; background-color: @tafs_panel; color: @tafs_ink; border: 1px dashed @tafs_soft; }
.tafs-kept-files .tafs-owner-bubble { background: none; border: none; color: @tafs_ink; opacity: 1; padding: 6px 4px 0 4px; }
button.tafs-unsent-act { background: none; border: none; box-shadow: none; padding: 0; min-height: 0; font-size: 14px; color: @tafs_soft; }
/* A sheet's bar buttons (Close, Done, Cancel): the app's accent, as the iPad's toolbar tint. */
button.tafs-unsent-act.tafs-bar-text { color: @tafs_amber_text; }
button.tafs-unsent-act.strong { color: @tafs_ink; font-weight: 600; }
/* The composer: the bar on the background with a soft shadow above it (`barBackground`), the field on the panel with a 1-point edge, corners of 20;
   Send the coach colour, Stop the ink, each a 40-point circle. */
.tafs-composer-bar { background-color: @tafs_background; box-shadow: 0 -2px 6px rgba(0, 0, 0, 0.06); }
.tafs-offline { background-color: @tafs_raised; border-radius: 10px; padding: 8px 12px; color: @tafs_ink; }
.tafs-composer { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 20px; }
textview.tafs-composer-text, textview.tafs-composer-text text { background: none; color: @tafs_ink; font-size: 16px; }
.tafs-composer scrolledwindow { background: none; }
button.tafs-send, button.tafs-stop { border-radius: 999px; min-width: 40px; min-height: 40px; padding: 0; border: none; box-shadow: none;
  background-image: none; color: @tafs_on_fill; }
button.tafs-send { background-color: @tafs_coach; }
button.tafs-send:disabled { background-color: alpha(@tafs_coach, 0.4); color: @tafs_on_fill; }
button.tafs-stop { background-color: @tafs_ink; }
/* A taf's chat: Send on the brand sweep (`Theme.brand`), white; a door's stamp in the blue, monospaced. */
button.tafs-send.brand { background-color: transparent; background-image: linear-gradient(135deg, BRAND0, BRAND1, BRAND2); color: white; }
button.tafs-send.brand:disabled { opacity: 0.4; color: white; }
.tafs-blue { color: @tafs_blue; }
.tafs-mono { font-family: monospace; }
/* Coach's bar: New conversation and its menu, plain icons in the ink. */
button.tafs-bar-icon, menubutton.tafs-bar-icon > button { background: none; border: none; box-shadow: none; color: @tafs_ink; min-width: 36px; min-height: 36px; padding: 0; }
/* CoachMode's `.tint(Theme.coach)`: its bar's buttons in Coach's blue. */
button.tafs-bar-icon.tafs-coach-tint, menubutton.tafs-bar-icon.tafs-coach-tint > button { color: @tafs_coach; }
button.tafs-unsent-act.tafs-coach-tint { color: @tafs_coach; font-size: 17px; }
button.tafs-bar-icon:hover, menubutton.tafs-bar-icon > button:hover { background-color: alpha(@tafs_ink, 0.06); }
/* Previous conversations: each chat on the panel, the one shown on the raised colour. */
.tafs-chat-line { background-color: @tafs_panel; border-radius: 12px; padding: 0 14px 0 0; }
.tafs-chat-line:dir(rtl) { padding: 0 0 0 14px; }
.tafs-chat-line.shown { background-color: @tafs_raised; }
button.tafs-chat-row { background: none; border: none; box-shadow: none; padding: 10px 14px; border-radius: 12px; }
button.tafs-chat-row:hover { background-color: alpha(@tafs_ink, 0.04); }

/* TafAvatar: the initial in white on the taf's colour, corners of 30% of its size. */
.tafs-avatar { color: white; font-weight: 700; }
AVATARS

/* The welcome's points: a 9-point dot in its colour. */
.tafs-point { border-radius: 5px; min-width: 9px; min-height: 9px; }
.tafs-point.ok { background-color: @tafs_ok; }
.tafs-point.amber { background-color: @tafs_amber; }
.tafs-point.no { background-color: @tafs_no; }
.tafs-point.dim { background-color: alpha(@tafs_dim, 0.4); }
/* The first pages: a picture on its own ground, corners of 20, and the example chat's bubbles. */
.tafs-first-picture { border-radius: 20px; padding: 20px; }
.tafs-first-picture.taf { background-color: alpha(@tafs_amber, 0.18); }
.tafs-first-picture.fingerprint { background-color: alpha(#FF4F7B, 0.16); }
.tafs-first-picture.own_card { background-color: alpha(@tafs_amber, 0.18); }
.tafs-first-picture.computer_and_phone { background-color: alpha(@tafs_blue, 0.12); }
.tafs-first-picture.pairing_code { background-color: alpha(@tafs_amber, 0.10); }
.tafs-first-picture.guide.fingerprint { background-color: alpha(@tafs_amber, 0.18); }
.tafs-first-picture.guide.taf { background-color: alpha(#FF4F7B, 0.16); }
.tafs-guide-dot { font-size: 9px; color: alpha(@tafs_ink, 0.22); }
.tafs-guide-dot-here { font-size: 9px; color: @tafs_amber; }
.tafs-guide-number { background-color: @tafs_amber; color: white; border-radius: 12px; min-width: 24px; min-height: 24px; font-size: 13px; font-weight: 700; }
.tafs-first-picture.chat { background-color: alpha(@tafs_blue, 0.12); }
.tafs-first-said { border-radius: 16px; padding: 10px 14px; }
.tafs-first-said.coach { background-color: @tafs_panel; }
.tafs-first-said.person { background-color: @tafs_blue; color: white; }

/* The Overview: a held call on the raised colour, corners of 12; a line between the grid's rows. */
button.tafs-held-row { background-color: @tafs_raised; background-image: none; border-radius: 12px; padding: 12px; border: none; box-shadow: none; min-height: 0; }
button.tafs-held-row:hover { background-color: shade(@tafs_raised, 0.97); }
separator.tafs-line { background-color: @tafs_line; min-height: 1px; }

/* A held call: the reason as an amber chip, the countdown monospaced 12, the taf's words on a wash. */
.tafs-ask-band { font-size: 14px; font-weight: 500; color: @tafs_amber_text; background-color: alpha(@tafs_amber, 0.14); border-radius: 12px; padding: 10px 12px; }
.tafs-chip { font-size: 12px; font-weight: 500; color: @tafs_amber_text; background-color: alpha(@tafs_amber, 0.14); border-radius: 999px; padding: 5px 10px; }
.tafs-countdown { font-size: 12px; }
.tafs-taf-says { background-color: alpha(@tafs_soft, 0.08); border-radius: 10px; padding: 10px; }
.tafs-taf-says .taf-about { font-size: 15px; font-weight: 600; }
.tafs-taf-says .taf-reason { font-size: 14px; }
.tafs-details title, .tafs-details > title > label { color: @tafs_blue; font-size: 13px; font-weight: 600; }
button.tafs-outline.refuse { color: @tafs_no; border-color: alpha(@tafs_no, 0.4); }

/* Account: the iPad's grouped list, a panel with corners of 26, rows 17 in the ink, a line between. */
list.tafs-group { background-color: @tafs_panel; border-radius: 26px; padding: 0 20px; }
list.tafs-group > row { padding: 14px 0; min-height: 24px; background: none; border-bottom: 1px solid @tafs_line; }
list.tafs-group > row:last-child { border-bottom: none; }
list.tafs-group > row:hover { background: none; }
button.tafs-row-button { background: none; box-shadow: none; border: none; padding: 0; min-height: 0; font-size: 17px; font-weight: 400; }
button.tafs-row-button > label { margin: 0; }
button.tafs-row-button.amber { color: @tafs_amber; }
button.tafs-row-button.amber-text { color: @tafs_amber_text; }
button.tafs-row-button.no { color: @tafs_no; }
button.tafs-row-button:disabled { opacity: 0.4; }
/* The system's segmented control: a capsule track in the system grey, the chosen segment a capsule on it. */
/* A row of Connect apps' list: the whole of it is pressed, and the one whose page stands beside the list keeps a tint. */
button.tafs-list-row { background: none; box-shadow: none; border: none; outline-offset: -2px; border-radius: 12px; margin: 2px -10px; padding: 10px; min-height: 40px; font-weight: normal; }
button.tafs-list-row:hover { background-color: alpha(@tafs_ink, 0.04); }
button.tafs-list-row.chosen { background-color: alpha(#4F6BFF, 0.10); }
/* The one press that a row asks for, in ink. */
button.tafs-ink-fill { background-color: @tafs_ink; background-image: none; color: @tafs_on_fill; border-color: @tafs_ink; }
button.tafs-ink-fill:hover { background-color: alpha(@tafs_ink, 0.88); }
.tafs-segmented { background-color: alpha(#767680, 0.12); border-radius: 17px; padding: 2px; }
.tafs-segmented button.segment { background: none; background-image: none; box-shadow: none; border: none; border-radius: 15px; min-height: 28px; font-size: 13px; font-weight: 500; color: @tafs_ink; }
.tafs-segmented button.segment:checked { background-color: @tafs_panel; box-shadow: 0 1px 3px alpha(black, 0.12); }

/* The Record: chips (the chosen one inverts), day headings, rows on the panel with corners of 14. */
button.tafs-chip-button { background-color: @tafs_panel; background-image: none; color: @tafs_soft; border: 1px solid @tafs_line; border-radius: 999px; padding: 5px 11px; min-height: 0; font-size: 13px; font-weight: 400; box-shadow: none; }
.tafs-taf-badge { background-color: @tafs_amber; color: #ffffff; border-radius: 999px; padding: 1px 7px; font-size: 11px; font-weight: 700; }
button.tafs-plain.tafs-file-picked { background-color: alpha(@tafs_ink, 0.06); border-radius: 10px; }
button.tafs-chip-button.selected { background-color: @tafs_ink; color: @tafs_on_fill; border-color: @tafs_ink; }
button.tafs-chip-button:checked { background-color: @tafs_ink; color: @tafs_on_fill; border-color: @tafs_ink; }
.tafs-taf-dot { border-radius: 4px; min-width: 8px; min-height: 8px; }
.tafs-day { font-family: monospace; font-size: 11px; font-weight: 500; color: @tafs_dim; }
.tafs-record-row { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 14px; padding: 14px; }
/* A row that opens its receipt: the row itself, at the column's edges like the heading (no
   button padding around it). */
button.tafs-record-line { padding: 0; margin: 0; border-radius: 14px; min-height: 0; }
/* The Record's search, as the iPad's: a white field with the line colour's edge. */
entry.tafs-record-search { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 12px; min-height: 44px; box-shadow: none; outline: none; }
.tafs-kind-dot { border-radius: 5px; min-width: 9px; min-height: 9px; }
.tafs-kind-dot.ok { background-color: @tafs_ok; }
.tafs-kind-dot.amber { background-color: @tafs_amber; }
.tafs-kind-dot.no { background-color: @tafs_no; }
/* The Card tab's band: warm where something asks, calm where nothing does. */
.tafs-band { background-color: alpha(@tafs_amber, 0.12); border: 1.5px solid alpha(@tafs_amber, 0.5); border-radius: 18px; padding: 16px; }
.tafs-band.calm { background-color: @tafs_panel; border-color: @tafs_line; }
.tafs-band-meter { background-color: @tafs_panel; border-radius: 12px; padding: 12px; }
.tafs-band.calm .tafs-band-meter { background-color: alpha(@tafs_ink, 0.05); }
progressbar.tafs-meter trough { min-height: 8px; border-radius: 4px; background-color: @tafs_line; background-image: none; border: none; }
progressbar.tafs-meter progress { min-height: 8px; border-radius: 4px; background-color: @tafs_ok; background-image: none; border: none; }
.tafs-foot-label { font-size: 13px; font-weight: 700; color: @tafs_soft; }
/* The Card's lines by category (design/card-lines-apple-mockup): a 7-point dot in the group's
   tone, each line on the panel, its category's name a chip on the raised. */
.tafs-may-do-dot { border-radius: 4px; min-width: 7px; min-height: 7px; }
.tafs-may-do-dot.ok { background-color: @tafs_ok; }
.tafs-may-do-dot.amber { background-color: @tafs_amber; }
.tafs-may-do-dot.blue { background-color: @tafs_blue; }
.tafs-may-do-dot.no { background-color: @tafs_no; }
.tafs-may-do-line { background-color: @tafs_panel; border-radius: 12px; padding: 9px 12px; }
.tafs-kind-dot.dim { background-color: @tafs_dim; }
.tafs-time { font-size: 12px; }
button.tafs-reads { background: none; box-shadow: none; border: none; color: @tafs_ok; font-size: 13px; font-weight: 400; padding: 0 4px; min-height: 0; }

/* A taf's page: the state chip (its colour on its colour at 15%), the Card bar, the small Card. */
.tafs-state-chip { font-size: 12px; font-weight: 500; border-radius: 999px; padding: 4px 10px; }
.tafs-state-chip.ok { color: @tafs_ok; background-color: alpha(@tafs_ok, 0.15); }
.tafs-state-chip.amber { color: @tafs_amber; background-color: alpha(@tafs_amber, 0.15); }
.tafs-state-chip.no { color: @tafs_no; background-color: alpha(@tafs_no, 0.15); }
.tafs-state-chip.soft { color: @tafs_soft; background-color: alpha(@tafs_soft, 0.15); }
.tafs-card-bar { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 14px; padding: 9px 14px; }
.tafs-card-mini { border-radius: 5px; color: alpha(white, 0.9); }
.tafs-card-mini.dimfill { background-color: @tafs_dim; }
.tafs-card-mini.faded { opacity: 0.4; }
.tafs-segmented button.segment:disabled { opacity: 0.4; }

/* tafs cloud's Activity filters: the system's bordered buttons, the chosen one in the amber as text. */
button.tafs-filter-bordered { background-color: alpha(@tafs_soft, 0.12); background-image: none; color: @tafs_soft; border: none; border-radius: 8px; padding: 5px 12px; min-height: 0; font-size: 15px; font-weight: 400; box-shadow: none; }
button.tafs-filter-bordered.selected { background-color: alpha(@tafs_amber_text, 0.15); color: @tafs_amber_text; }

/* A Card's face: white on its colour, corners of 18; each Card behind a shade darker. */
.tafs-face { color: white; border-radius: 18px; padding: 16px; }
.tafs-face.dimfill { background-color: @tafs_dim; }
.tafs-face.faded { opacity: 0.4; }
.tafs-face-words { opacity: 0.9; }
.tafs-face-caption { opacity: 0.75; }
.tafs-face-shade { background-color: black; border-radius: 18px; }
.tafs-face-clip { border-radius: 18px; box-shadow: 0 -2px 4px alpha(black, 0.16); }
.tafs-env-pill { font-family: monospace; font-size: 10px; font-weight: 600; letter-spacing: 0.6px; background-color: alpha(white, 0.22); border-radius: 999px; padding: 2px 6px; color: white; }
/* A way's state on this account (`BrowserWayRow`'s pill): 11 semibold, soft on soft at 12%. */
.tafs-way-pill { font-size: 11px; font-weight: 600; color: @tafs_soft; background-color: alpha(@tafs_soft, 0.12); border-radius: 999px; padding: 2px 8px; }
/* A saved sign-in's initials tile (the iPad's 28-point square, corners of 7), and Sign in again in the
   amber when the sign-in needs the person. */
.tafs-initials { background-color: alpha(@tafs_soft, 0.1); border-radius: 7px; }
.tafs-amber-button { background-color: @tafs_amber; color: white; border-radius: 8px; }

/* Plan & usage: a panel's edge in its tone at 50%, the meter's fill, a panel that opens. */
.tafs-panel.edge-no { border-color: alpha(@tafs_no, 0.5); }
.tafs-panel.edge-amber { border-color: alpha(@tafs_amber, 0.5); }
/* A Record line's receipt: checked, its edge in ok at 40%; the timeline's ring and its line. */
/* Account › Alerts: an alert as it shows. */
.tafs-alert-example { background-color: @tafs_raised; border-radius: 18px; padding: 12px; }
/* A kept run: a link to its own page, its lines where the panel's are. */
button.tafs-run-row { padding: 0; margin: 0; min-height: 0; border-radius: 8px; }
button.tafs-run-row:hover { background-color: alpha(@tafs_ink, 0.04); }
.tafs-panel.edge-ok { border-color: alpha(@tafs_ok, 0.4); }
.tafs-step-ring { min-width: 10px; min-height: 10px; border-radius: 999px; border: 2px solid @tafs_dim; background-color: @tafs_panel; }
.tafs-step-rule { min-width: 2px; background-color: @tafs_line; }
.tafs-meter.ok { color: @tafs_ok; }
.tafs-meter.amber { color: @tafs_amber_text; }
.tafs-meter.no { color: @tafs_no; }
button.tafs-panel-link { background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 18px; padding: 16px; box-shadow: none; }
button.tafs-back { background: none; border: none; box-shadow: none; color: @tafs_amber_text; padding: 4px 8px; }

/* Connect apps: the inset list's group, its buttons as rows, the search, a Connect as wide as its words. */
.tafs-group { background-color: @tafs_panel; border-radius: 26px; padding: 0 20px; }
button.tafs-list-button { background-color: @tafs_panel; background-image: none; border: none; border-radius: 18px; padding: 16px; box-shadow: none; color: @tafs_amber_text; font-size: 17px; font-weight: 400; }
button.tafs-list-button label { font-size: 17px; }
button.tafs-list-button > label { margin: 0; }
/* The search capsule (`.searchable`): white with the line colour's edge, as the iPad's. */
entry.tafs-search, .tafs-search { border-radius: 999px; min-height: 36px; background-color: @tafs_panel; border: 1px solid @tafs_line; box-shadow: none; outline: none; }
button.tafs-outline.compact { min-height: 30px; padding: 8px 16px; }
button.tafs-list-button label { margin: 0; }
.tafs-ok { color: @tafs_ok; }

/* Devices: the round back button, a text button in red. */
/* Account: the chevron at the foot while there's more below, over a fade to the background. */
.tafs-more-below { background-image: linear-gradient(to bottom, alpha(@tafs_background, 0), @tafs_background); }
menubutton.tafs-attach > button { min-width: 40px; min-height: 40px; padding: 0; border-radius: 999px; background: @tafs_panel; border: 1px solid @tafs_line; box-shadow: none; color: @tafs_ink; }
button.tafs-round-back { background-color: @tafs_panel; border-radius: 999px; min-width: 44px; min-height: 44px; padding: 0; box-shadow: none; border: none; color: @tafs_ink; }
.tafs-pushed headerbar button.back { background-color: @tafs_panel; border-radius: 999px; min-width: 44px; min-height: 44px; padding: 0; box-shadow: none; border: none; color: @tafs_ink; }
.tafs-pushed headerbar { min-height: 60px; }
button.tafs-text-button { background: none; border: none; box-shadow: none; padding: 4px 0; font-size: 17px; }
button.tafs-text-button.refuse { color: @tafs_no; }

/* The calendar. */
button.tafs-chevron { background: none; border: none; box-shadow: none; color: @tafs_amber_text; padding: 4px; min-width: 0; min-height: 0; }
button.tafs-today-pill { background: none; box-shadow: none; border: 1px solid alpha(@tafs_ink, 0.4); border-radius: 999px; min-height: 40px; padding: 0 16px; color: @tafs_ink; font-size: 15px; font-weight: 500; }
button.tafs-today-pill.at-today { color: @tafs_soft; border-color: alpha(@tafs_ink, 0.2); }
menubutton.tafs-date-pill > button { background-color: alpha(@tafs_ink, 0.06); background-image: none; border: none; box-shadow: none; border-radius: 999px; padding: 6px 14px; color: @tafs_ink; font-size: 17px; }
.tafs-navigator { background-color: @tafs_panel; border-radius: 14px; padding: 14px; }
button.tafs-day-cell { background: none; box-shadow: none; border: 1.5px solid transparent; border-radius: 8px; padding: 2px; min-height: 0; min-width: 0; }
button.tafs-day-cell.selected { background-color: alpha(@tafs_amber, 0.18); }
button.tafs-day-cell.today { border-color: @tafs_amber; }
.tafs-out-of-month { color: alpha(@tafs_dim, 0.6); }
.tafs-mark { min-width: 5px; min-height: 5px; border-radius: 999px; }
.tafs-mark.on-amber { background-color: @tafs_amber_ink; }
button.tafs-strip-cell { background-color: @tafs_panel; background-image: none; box-shadow: none; border: 1.5px solid transparent; border-radius: 12px; padding: 0; min-width: 0; }
button.tafs-strip-cell.selected { background-color: @tafs_amber; }
button.tafs-strip-cell.today { border-color: @tafs_amber; }
.tafs-amber-ink { color: @tafs_amber_ink; }
/* A button's place in a row that wraps: no room of its own, so the row begins where the lines above it do. */
flowboxchild.tafs-place { padding: 0; min-width: 0; min-height: 0; }
button.tafs-plain { background: none; border: none; box-shadow: none; padding: 0; min-height: 0; min-width: 0; }
/* A recipe on Coach's empty chat (`recipeRow`): a raised row, edged in the line. */
button.tafs-recipe-row { background: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 14px; padding: 12px 14px; box-shadow: none; }
.tafs-hour { border-top: 1px solid @tafs_line; }
.tafs-slot { border-radius: 6px; padding: 3px 6px; }
.tafs-dot7 { min-width: 7px; min-height: 7px; border-radius: 999px; }
.tafs-dot9 { min-width: 9px; min-height: 9px; border-radius: 999px; }
/* A taf's item (`TafItemCardView`): its state as a pill in its tone, a step's dot, and someone else's words set apart by a bar. */
.tafs-item-pill { border-radius: 999px; padding: 3px 8px; background-color: alpha(@tafs_dim, 0.14); }
.tafs-item-pill.tafs-ok { background-color: alpha(@tafs_ok, 0.14); }
.tafs-item-pill.tafs-amber-text { background-color: alpha(@tafs_amber, 0.14); }
.tafs-item-pill.tafs-blue { background-color: alpha(@tafs_blue, 0.14); }
.tafs-item-pill.tafs-no { background-color: alpha(@tafs_no, 0.14); }
.tafs-dot7.dot-ok { background-color: @tafs_ok; }
.tafs-dot7.dot-amber { background-color: @tafs_amber; }
.tafs-dot7.dot-blue { background-color: @tafs_blue; }
.tafs-dot7.dot-no { background-color: @tafs_no; }
/* A taf's item laid out by its fields (the typed items mockup, frame 2): the whole card is one button
   with no chrome of its own, outlined in the amber and lightly washed when it waits on the person;
   its steps fold into a bar of 4px segments in their tones. */
button.tafs-item-card { background: none; border: none; box-shadow: none; padding: 0; min-height: 0; }
.tafs-panel.tafs-item-waiting { border: 2px solid alpha(@tafs_amber, 0.55); background-color: mix(@tafs_panel, @tafs_amber, 0.05); }
.tafs-item-segment { min-height: 4px; border-radius: 2px; background-color: alpha(@tafs_dim, 0.3); }
.tafs-item-segment.dot-ok { background-color: @tafs_ok; }
.tafs-item-segment.dot-amber { background-color: @tafs_amber; }
.tafs-item-segment.dot-blue { background-color: @tafs_blue; }
.tafs-item-segment.dot-no { background-color: @tafs_no; }
.tafs-dot7.dot-dim { background-color: @tafs_dim; }
.tafs-quote-bar { min-width: 2px; border-radius: 1px; background-color: @tafs_line; }
.tafs-quoted { font-style: italic; }
.tafs-event { background-color: @tafs_panel; border-radius: 10px; padding: 10px; }

button.tafs-share-button { background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 999px; padding: 7px 12px; box-shadow: none; }
.tafs-person-badge { background-color: @tafs_raised; border-radius: 999px; color: @tafs_ink; font-size: 14px; font-weight: 600; }

button.tafs-row-button { background: none; border: none; box-shadow: none; padding: 14px 0; font-size: 17px; font-weight: 400; }
button.tafs-row-button.tafs-amber-text { color: @tafs_amber_text; }
button.tafs-row-button.tafs-amber { color: @tafs_amber; }
button.tafs-row-button.tafs-no { color: @tafs_no; }
list.tafs-group > row button.tafs-row-button { padding: 0; min-height: 24px; }
button.tafs-link.tafs-no { color: @tafs_no; }
.tafs-strip-bar { background-color: @tafs_line; border-radius: 999px; }

.tafs-code { font-family: monospace; font-size: 34px; font-weight: 600; color: @tafs_ink; }
.tafs-mono { font-family: monospace; }
.tafs-code-block { border-radius: 12px; font-size: 12px; }
.tafs-shot { border: 1px solid alpha(@tafs_dim, 0.3); border-radius: 6px; }
.tafs-notice { background-color: @tafs_panel; border-bottom: 1px solid @tafs_line; padding: 12px 24px; }
spinner { color: @tafs_amber; }
headerbar { background-color: @tafs_background; background-image: none; box-shadow: none; color: @tafs_ink; }
headerbar button { color: @tafs_amber_text; }
/* Over a screen whose own colours reach the window's top: the first window's two halves. */
headerbar.tafs-over { background: none; }
link, label link { color: @tafs_amber_text; }
/* A taf's knocks: the panel's edge in amber at 45%; a stranger's knock on amber at 7%, a
   paired sender's calmly; Do it in amber, Pair outlined, Ignore plain. */
.tafs-panel.knocks-edge { border-color: alpha(@tafs_amber, 0.45); }
switch.tafs-ok-switch:checked { background-color: @tafs_ok; }
button.tafs-app-row { padding: 12px; border-radius: 14px; background-color: @tafs_panel; border: 1px solid @tafs_line; box-shadow: none; }
button.tafs-search-capsule { background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 999px; box-shadow: none; min-height: 46px; padding: 0 14px; }
menubutton.tafs-service-menu > button { background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 14px; box-shadow: none; min-height: 44px; padding: 0 14px; }
button.tafs-remote { background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; border-radius: 16px; box-shadow: none; color: @tafs_ink; }
button.tafs-remote-power { background-color: @tafs_ink; background-image: none; border: 1px solid @tafs_line; border-radius: 26px; box-shadow: none; color: white; }
button.tafs-remote-power.paused { background-color: @tafs_dim; }
menubutton.tafs-plain > button { background: none; background-image: none; border: none; box-shadow: none; padding: 0; }
button.tafs-outline.tafs-ok { color: @tafs_ok; border-color: alpha(@tafs_ok, 0.5); }
button.tafs-link.tafs-big-link { font-size: 15px; }
button.tafs-ring-node { padding: 5px; border-radius: 14px; background-color: @tafs_panel; background-image: none; border: 1px solid @tafs_line; box-shadow: none; }
button.tafs-ring-plus { border-radius: 999px; background-color: @tafs_raised; border: 1px dashed @tafs_line; box-shadow: none; min-width: 46px; min-height: 46px; padding: 0; color: @tafs_amber; }
button.tafs-link.tafs-tint-link { font-size: 17px; font-weight: 400; color: @tafs_amber; padding: 2px 0; }
.tafs-knock { padding: 12px; border-radius: 16px; background-color: alpha(@tafs_amber, 0.07); border: 1px solid alpha(@tafs_amber, 0.45); }
.tafs-knock.paired { background-color: @tafs_panel; border-color: alpha(@tafs_ink, 0.2); }
button.tafs-knock-do { background: @tafs_amber; color: white; font-size: 14px; font-weight: 600; border-radius: 999px; padding: 8px 14px; border: none; box-shadow: none; min-height: 0; }
button.tafs-knock-pair { background: none; color: @tafs_ink; font-size: 14px; font-weight: 500; border-radius: 999px; padding: 8px 12px; border: 1px solid alpha(@tafs_ink, 0.2); box-shadow: none; min-height: 0; }
button.tafs-knock-ignore { background: none; color: @tafs_soft; font-size: 14px; font-weight: 500; padding: 8px 12px; border: none; box-shadow: none; min-height: 0; }
/* A taf's mail threads: each row a knock's card that opens its thread. */
button.tafs-case-row { padding: 0; background: none; border: none; box-shadow: none; }
.tafs-do-it-field { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 12px; padding: 6px; font-size: 15px; }
/* The sign-in's phone half: the QR on its white card, 20 round, with a soft shadow. */
.tafs-qr-card { background-color: white; border-radius: 20px; padding: 16px; box-shadow: 0 10px 18px alpha(black, 0.14); }
/* Your brief: an urgent decision's edge in red at 50%, its badge white on red; Coach's pick on its
   wash, corners of 12; why it can't wait on red at 8%, corners of 10; the next move's edge in amber
   at 35%; a case's 7-point dot in its state's colour. */
.tafs-panel.edge-move { border-color: alpha(@tafs_amber, 0.35); }
.tafs-urgent { background-color: @tafs_no; color: @tafs_on_fill; border-radius: 999px; padding: 4px 7px; }
.tafs-recommends { background-color: @tafs_coach_wash; border-radius: 12px; padding: 12px; }
.tafs-cant-wait { background-color: alpha(@tafs_no, 0.08); border-radius: 10px; padding: 10px; }
.tafs-case-dot { border-radius: 999px; min-width: 7px; min-height: 7px; }
.tafs-case-dot.ok { background-color: @tafs_ok; }
.tafs-case-dot.amber { background-color: @tafs_amber; }
.tafs-case-dot.dim { background-color: @tafs_dim; }
/* OutlineButtonStyle(color:) in the amber as text, and in Coach's colour. */
button.tafs-outline.amber { color: @tafs_amber_text; border-color: alpha(@tafs_amber_text, 0.5); }
button.tafs-outline.coach { color: @tafs_coach; border-color: alpha(@tafs_coach, 0.5); }
/* A label chip (`LabelChip`): its name and count on the panel with a 1-point edge, a capsule 32
   high; inverted when chosen; an amber dot while one of its tafs waits. */
button.tafs-label-chip { background-color: @tafs_panel; background-image: none; color: @tafs_ink; border: 1px solid @tafs_line;
  border-radius: 999px; padding: 0 12px; min-height: 32px; box-shadow: none; }
button.tafs-label-chip.selected { background-color: @tafs_ink; color: @tafs_on_fill; border-color: @tafs_ink; }
/* A mission's log (`LogRow`): on the panel with a 1-point edge, corners of 12, a 3-point edge in its
   kind's colour; the kind in that colour on it at 12%; evidence in Coach's colour on its wash. */
.tafs-log-row { background-color: @tafs_panel; border: 1px solid @tafs_line; border-radius: 12px; }
.tafs-log-edge { min-width: 3px; }
.tafs-log-edge.ok { background-color: @tafs_ok; }
.tafs-log-edge.blue { background-color: @tafs_blue; }
.tafs-log-edge.amber { background-color: @tafs_amber; }
.tafs-log-edge.ink { background-color: @tafs_ink; }
.tafs-log-edge.dim { background-color: @tafs_dim; }
.tafs-log-edge.line { background-color: @tafs_line; }
.tafs-log-kind { border-radius: 999px; padding: 2px 6px; }
.tafs-log-kind.ok { color: @tafs_ok; background-color: alpha(@tafs_ok, 0.12); }
.tafs-log-kind.blue { color: @tafs_blue; background-color: alpha(@tafs_blue, 0.12); }
.tafs-log-kind.amber { color: @tafs_amber; background-color: alpha(@tafs_amber, 0.12); }
.tafs-log-kind.ink { color: @tafs_ink; background-color: alpha(@tafs_ink, 0.12); }
.tafs-log-kind.dim { color: @tafs_dim; background-color: alpha(@tafs_dim, 0.12); }
.tafs-evidence { color: @tafs_coach; background-color: @tafs_coach_wash; border-radius: 999px; padding: 2px 6px; }
/* A taf's labels on its line (`TafLabels`): 11 medium, soft, on the raised colour. */
.tafs-taf-label { color: @tafs_soft; background-color: @tafs_raised; border-radius: 999px; padding: 2px 7px; }
/* FileBadge: the type in small bold letters on the soft colour, a quarter-round square. */
.tafs-file-badge { font-size: 10px; font-weight: 700; color: @tafs_background; background-color: @tafs_soft; border-radius: 10px; min-width: 40px; min-height: 40px; }
.tafs-chip-dot { background-color: @tafs_amber; border-radius: 999px; min-width: 6px; min-height: 6px; }
"#;

/// The style sheet for one appearance.
pub fn css(dark: bool) -> String {
    let mut avatars = String::new();
    for (i, hex) in TAF_COLORS.iter().enumerate() {
        avatars.push_str(&format!(
            ".tafs-avatar.c{i}, .tafs-taf-dot.c{i}, .tafs-card-mini.c{i}, .tafs-face.c{i}, .tafs-mark.c{i}, .tafs-dot7.c{i}, .tafs-dot9.c{i} {{ background-color: #{hex:06x}; }}\n.tafs-slot.c{i} {{ background-color: alpha(#{hex:06x}, 0.16); }}\n"
        ));
    }
    let shapes = SHAPES
        .replace("BRAND0", &format!("#{:06x}", BRAND[0]))
        .replace("BRAND1", &format!("#{:06x}", BRAND[1]))
        .replace("BRAND2", &format!("#{:06x}", BRAND[2]))
        .replace("AVATARS", &avatars);
    let dark_controls = if dark {
        // In dark, the track at 24% and the chosen segment the system's #636366, so it stands out.
        ".tafs-segmented { background-color: alpha(#767680, 0.24); }\n.tafs-segmented button.segment:checked { background-color: #636366; }\n"
    } else {
        ""
    };
    colours(dark) + &shapes + dark_controls
}

/// The avatar's colour class for a taf's colour index (`Theme.tafColor`).
pub fn avatar_class(index: i64) -> String {
    let hex = taf_color(index);
    let i = TAF_COLORS.iter().position(|c| *c == hex).unwrap_or(0);
    format!("c{i}")
}

thread_local! {
    static TINTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A name for a widget a tint's rule selects: the app's own, never an id tafs cloud sent (one with
/// a space or a brace would break the rule, or add another to the app's style sheet).
pub fn tint_name(prefix: &'static str) -> String {
    let n = TINTED.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    format!("tint-{prefix}-{n}")
}

/// Whether a widget's name may go in a selector as it is: letters, digits, `-` and `_` only.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A rule for one named widget, at the app's priority: the colour tafs cloud sends for a thing
/// (a recipe's category) has no class of its own. `color` is `#RRGGBB`, read and checked, and the
/// name is `tint_name`'s; any other name gets no rule.
fn name_rule(widget: &impl IsA<gtk::Widget>, rule: &str) {
    if !plain_name(&widget.widget_name()) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(rule);
    gtk::style_context_add_provider_for_display(
        &widget.display(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

/// A category's chip in its colour (`RecipeHome.chip`): its words and edge in it, and its fill
/// once picked.
pub fn tint_chip(chip: &gtk::ToggleButton, color: &str) {
    let name = chip.widget_name();
    name_rule(
        chip,
        &format!(
            "button#{name} {{ color: {color}; border-color: {color}; }} \
             button#{name}:checked {{ background-color: {color}; color: @tafs_on_fill; border-color: {color}; }}"
        ),
    );
}

/// A recipe's card edge in its category's colour (`RecipeRow`'s 4-wide leading bar).
pub fn tint_edge(card: &gtk::Box, color: &str) {
    let name = card.widget_name();
    name_rule(
        card,
        &format!("#{name} {{ box-shadow: inset 4px 0 0 {color}; }}"),
    );
}

/// A strip job's 4-wide bar in its category's colour.
pub fn tint_bar(bar: &gtk::Box, color: &str) {
    let name = bar.widget_name();
    name_rule(bar, &format!("#{name} {{ background-color: {color}; }}"));
}

/// A menu where nothing can be seen through a window: each colour is a solid one, since what shows through is black.
const PLAIN_MENUS: &str = "popover.background { background: @tafs_panel; padding: 0; border: 1px solid mix(@tafs_panel, @tafs_ink, 0.15); } \
    popover.background > contents { margin: 0; border-radius: 0; box-shadow: none; border: none; } \
    popover.background > arrow { background: none; border: none; min-height: 0; min-width: 0; } \
    tooltip.background { border-radius: 0; box-shadow: none; margin: 0; }";

/// Loads the style sheet, and loads it again when the appearance changes.
pub fn install(display: &gtk::gdk::Display) {
    let provider = gtk::CssProvider::new();
    let manager = adw::StyleManager::default();
    provider.load_from_string(&css(manager.is_dark()));
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    manager.connect_dark_notify(move |m| provider.load_from_string(&css(m.is_dark())));
    // A desktop with no window effects draws nothing through a window: what's clear around a menu, its shadow, its round
    // corners and its arrow, comes out black. There a menu is a plain box with an edge.
    let plain = gtk::CssProvider::new();
    let set = {
        let plain = plain.clone();
        move |d: &gtk::gdk::Display| {
            plain.load_from_string(if d.is_composited() { "" } else { PLAIN_MENUS })
        }
    };
    set(display);
    display.connect_composited_notify(set);
    gtk::style_context_add_provider_for_display(
        display,
        &plain,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    gtk::IconTheme::for_display(display).add_resource_path("/dev/kiff/tafs/icons");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's lines are partly clear, and with no window effects what's behind a menu is black: its edge came out black.
    #[test]
    fn a_plain_menu_has_solid_colours() {
        assert!(!PLAIN_MENUS.contains("tafs_line"));
        for dark in [false, true] {
            for name in ["panel", "ink"] {
                let css = super::css(dark);
                let line = css
                    .lines()
                    .find(|l| l.starts_with(&format!("@define-color tafs_{name} ")))
                    .unwrap();
                assert!(line.contains('#') || line.contains("rgb("), "{line}");
            }
        }
    }

    /// A shadow is dark in both appearances: in the text's colour it would glow round a box in the dark.
    /// Attack: Tab went on to the arrow that sends, and nothing showed that it stood there.
    #[test]
    fn the_arrows_show_that_the_keyboard_is_on_them() {
        for dark in [false, true] {
            let css = super::css(dark);
            for arrow in ["button.tafs-send", "button.tafs-stop"] {
                let rule = css
                    .lines()
                    .find(|l| l.contains(&format!("{arrow}:focus-visible")))
                    .unwrap_or_else(|| panic!("{arrow}"));
                assert!(rule.contains("outline: 2px solid"), "{rule}");
            }
        }
    }

    #[test]
    fn a_shadow_never_takes_the_texts_colour() {
        for dark in [false, true] {
            for line in super::css(dark)
                .lines()
                .filter(|l| l.contains("box-shadow:"))
            {
                let shadow = line.split("box-shadow:").nth(1).unwrap();
                let shadow = shadow.split(';').next().unwrap();
                assert!(!shadow.contains("tafs_ink"), "{line}");
            }
        }
    }

    #[test]
    fn a_tints_rule_names_only_the_apps_own_widgets() {
        let a = tint_name("chip");
        let b = tint_name("chip");
        assert_ne!(a, b);
        assert!(plain_name(&a));
        // An id as tafs cloud might send one never makes a selector.
        for id in ["money } * { color: red", "a b", "x{", "", "é"] {
            assert!(!plain_name(id), "{id}");
        }
    }
}
