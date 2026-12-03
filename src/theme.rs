//! The Longshot launcher's style, taken from its code (MagicBeanDev/LongshotLauncher, ui/widgets.slint, global `Ink`, read on
//! 28/11/2026); the launcher's Inter fonts (OFL licence). The page frame takes the profile colour, like the launcher.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};
use std::sync::{Arc, OnceLock};

const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
pub const FOND: Color32 = c(0x0d0a08); // Ink.black: top bar, cards
pub const PANNEAU: Color32 = c(0x211710); // Ink.page: left column
pub const PUITS: Color32 = c(0x16100b); // Ink.well: fields, bar backgrounds
pub const RELIEF: Color32 = c(0x1a1411); // the profile picker of the top bar: chips
pub const RANGEE: Color32 = c(0x1c1611); // every other row of the lists (Progress: #1c1611e6, a warm step above the card)
pub const BORD_RELIEF: Color32 = c(0x3a2c24);
pub const CHOISI: Color32 = c(0x3b2c20); // Ink.selected
pub const FILET: Color32 = c(0x4b3b2e); // Ink.line
pub const CREME: Color32 = c(0xf2e3c6); // Ink.text
pub const SABLE: Color32 = c(0xd8bc8c); // Ink.sand
pub const ATTENUE: Color32 = c(0xc4b092); // Ink.muted: notes, counters
pub const SAUGE: Color32 = c(0x7f9d53); // Ink.sage: what is done; default profile colour
pub const MOUTARDE: Color32 = c(0xd8a840); // Ink.mustard: selection, to do
pub const DISCRET: Color32 = c(0x7d6f5e); // a line not feasible yet: its padlock
pub const ALERTE: Color32 = c(0xd98e6c); // soft alert: what is still missing for a line
pub const CONTOUR_BOUTON: Color32 = Color32::from_rgba_premultiplied(0x9a, 0x91, 0x7e, 0x66); // Ink.button-outline #f2e3c666
pub const BANDE: [Color32; 5] = [c(0xa9573c), MOUTARDE, SABLE, SAUGE, c(0x56643a)]; // ColourStripe

/// The launcher profile's colour (profile.json, « color »), else the launcher's sage.
static PROFIL: OnceLock<Color32> = OnceLock::new();
pub fn profil() -> Color32 {
    *PROFIL.get().unwrap_or(&SAUGE)
}

/// The fonts: Inter everywhere; « titre » = Inter Bold, « fort » = Inter SemiBold.
pub fn titre(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("titre".into()))
}
pub fn fort(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("fort".into()))
}

pub fn appliquer(ctx: &egui::Context, couleur_profil: Option<[u8; 3]>) {
    if let Some([r, g, b]) = couleur_profil {
        let _ = PROFIL.set(Color32::from_rgb(r, g, b));
    }
    let mut f = FontDefinitions::default();
    for (nom, octets) in [
        ("inter", &include_bytes!("../assets/Inter-Regular.ttf")[..]),
        (
            "inter-fort",
            &include_bytes!("../assets/Inter-SemiBold.ttf")[..],
        ),
        (
            "inter-titre",
            &include_bytes!("../assets/Inter-Bold.ttf")[..],
        ),
    ] {
        f.font_data
            .insert(nom.into(), Arc::new(FontData::from_static(octets)));
    }
    // Inter first; egui's fonts stay behind for the symbols (✔ ▶ •)
    f.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    let repli = f.families[&FontFamily::Proportional].clone();
    for (famille, police) in [("titre", "inter-titre"), ("fort", "inter-fort")] {
        let mut l = vec![police.to_string()];
        l.extend(repli.iter().skip(1).cloned());
        f.families.insert(FontFamily::Name(famille.into()), l);
    }
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Heading, titre(22.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANNEAU;
        v.window_fill = FOND;
        v.extreme_bg_color = PUITS; // search field, bar backgrounds
        v.faint_bg_color = PUITS;
        v.override_text_color = Some(CREME);
        v.weak_text_color = Some(ATTENUE);
        v.hyperlink_color = MOUTARDE;
        v.selection.bg_fill = CHOISI;
        v.selection.stroke = Stroke::new(2.0, MOUTARDE);
        v.window_corner_radius = CornerRadius::same(14);
        // launcher buttons: radius 10, translucent cream outline of 2 px; hover and choice on a « selected » background,
        // the choice (and the focus) edged in mustard
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, FILET);
        w.noninteractive.fg_stroke = Stroke::new(1.0, CREME);
        for (etat, fond, bord) in [
            (&mut w.inactive, Color32::TRANSPARENT, CONTOUR_BOUTON),
            (&mut w.hovered, CHOISI, CONTOUR_BOUTON),
            (&mut w.active, CHOISI, MOUTARDE),
        ] {
            etat.bg_fill = fond;
            etat.weak_bg_fill = fond;
            etat.bg_stroke = Stroke::new(2.0, bord);
            etat.fg_stroke = Stroke::new(1.0, CREME);
            etat.corner_radius = CornerRadius::same(10);
            etat.expansion = 0.0;
        }
        w.open.weak_bg_fill = CHOISI;
    });
}
