//! Lenses of Truth: a window that shows live the progress of the most recent Longshot save (read only unless the edit setting is on).
//! Usage: `lenses-of-truth [--save PATH/progress.sav] [--catalogue PATH] [--par-zone] [--reglages]`; the same as text: `lenses-of-truth-console`.
#![windows_subsystem = "windows"]

use eframe::egui::{self, Color32, RichText};
use lenses_of_truth::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod theme;

#[derive(Clone, Copy, PartialEq)]
enum Vue {
    Chapitre(usize),
    Zone(usize), // rank in the list of areas (sorted, stable from one frame to the next)
    Manque,      // everything missing, from past chapters up to the current one
}

struct Appli {
    suivi: Option<Suivi>,
    erreur: String,
    par_zone: bool, // sort by area (and in each area, by chapter) rather than by chapter
    choix: Option<Vue>, // None: follow the current chapter (or the area you are in)
    tout: bool,
    faisable_seul: bool, // show only what the save already allows to do
    filtre: String,
    relu: Option<Instant>,
    reglages: Option<String>, // the settings window is open: the folder being typed
    a_appliquer: Option<Option<PathBuf>>, // save folder chosen (None inside: found on its own)
    slot_choisi: Option<Option<String>>, // slot picked at the top (None inside: the most recent), applied at the next frame
    message: String,
    fenetre: String,                // stored window place (« x,y,width,height,max »)
    fenetre_bouge: Option<Instant>, // the window moved: its place is stored one second later (not at every frame)
    autofocus: bool, // sorted by area: go back to the area you are in as soon as you change it (« autofocus » setting)
    dernier_lieu: Option<String>,
    maj: Arc<Mutex<EtatMaj>>, // a newer release found on GitHub at start (« maj » setting), and its download
    edition: bool, // a click on an item's mark changes the save (« edition » setting, off by default)
    a_cocher: Option<(usize, PathBuf)>, // item clicked in edit mode (catalogue index, save shown then), ticked at the next frame
    info: String,                       // what the last change did, or why it was refused
}

/// Where the update stands: nothing (up to date, check off or failed quietly), a newer release, downloading, or an
/// error while replacing the program.
#[derive(Clone)]
enum EtatMaj {
    Rien,
    Dispo(lenses_of_truth::maj::Nouvelle),
    EnCours,
    Erreur(String),
}

/// The areas in the order the story leads to them (an unknown area goes last).
const ORDRE_ZONES: &[&str] = &[
    "KokiriForest",
    "InsideTheDekuTree",
    "LostWood",
    "SacredForestMeadow",
    "HyruleField",
    "LonLonRanch",
    "Market",
    "HyruleCastle",
    "KakarikoVillage",
    "Graveyard",
    "DeathMountainTrail",
    "GoronCity",
    "DodongoCavern",
    "DeathMountainCrater",
    "ZoraRiver",
    "ZoraDomain",
    "ZoraFountain",
    "InsideJabuJabuBelly",
    "LakeHylia",
    "TimeTemple",
    "ForestTemple",
    "BossRush",
    "FireTemple",
    "IceCavern",
    "WaterTemple",
    "BottomOfTheWell",
    "ShadowTemple",
    "GerudoValley",
    "GerudoFortress",
    "GerudoTrainingGround",
    "HountedWasteland",
    "DesertColossus",
    "SpiritTemple",
    "GanonCastle",
    "InsideGanonCastle",
];

impl eframe::App for Appli {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // read the save at most twice a second, and repaint at least as often (the « … ago » texts)
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let Appli {
            suivi,
            erreur,
            par_zone,
            choix,
            tout,
            faisable_seul,
            filtre,
            relu,
            reglages,
            a_appliquer,
            slot_choisi,
            message,
            fenetre,
            fenetre_bouge,
            autofocus,
            dernier_lieu,
            maj,
            edition,
            a_cocher,
            info,
        } = self;
        retenir_place(ui.ctx(), fenetre, fenetre_bouge);
        let Some(s) = suivi else {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                ui.heading(t(
                    "Le catalogue est introuvable",
                    "The catalogue cannot be found",
                ));
                ui.label(erreur.as_str());
            });
            return;
        };
        // a folder chosen in the settings: store it, then read again right away
        if let Some(d) = a_appliquer.take() {
            *message = match ecrire_reglage_dossier(d.as_deref()) {
                Ok(()) => String::new(),
                Err(e) => format!(
                    "{} {}",
                    t("Réglage non enregistré :", "Setting not saved:"),
                    e
                ),
            };
            s.dossier = d;
            *relu = None;
        }
        // a slot picked at the top: store it, then read again right away
        if let Some(c) = slot_choisi.take() {
            if let Err(e) = ecrire_reglage("slot", c.as_deref().unwrap_or_default()) {
                *message = format!(
                    "{} {}",
                    t("Réglage non enregistré :", "Setting not saved:"),
                    e
                );
            }
            s.slot = c;
            *relu = None;
        }
        if relu.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
            s.tick();
            *relu = Some(Instant::now());
        }
        // an item clicked in edit mode: change the save, then it is read again
        if let Some((k, montre)) = a_cocher.take() {
            *info = s
                .cocher(k, &montre)
                .unwrap_or_else(|e| format!("{} {}", t("Non modifiée :", "Not changed:"), e));
            *relu = None;
        }
        let s: &Suivi = s;
        fenetre_reglages(
            ui.ctx(),
            reglages,
            autofocus,
            edition,
            a_appliquer,
            message,
            s.dossier.as_deref(),
        );
        let cat = &s.cat;
        let Some(e) = &s.actuel else {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                ui.add_space(24.0);
                ui.label(RichText::new(t("En attente d'une sauvegarde de Longshot…", "Waiting for a Longshot save…")).font(theme::titre(28.0)));
                ui.add_space(8.0);
                ui.label(match &s.dossier {
                    Some(d) => format!("{} {}", t("Aucune sauvegarde pour l'instant dans", "No save yet in"), d.display()),
                    None => t("Aucune sauvegarde trouvée dans les dossiers habituels de Longshot et de son lanceur.", "No save found in the usual Longshot and launcher folders.").into(),
                });
                ui.label(t("Si tes sauvegardes sont ailleurs, indique leur dossier :", "If your saves are somewhere else, point to their folder:"));
                ui.add_space(6.0);
                if bouton_reglages(ui).clicked() {
                    *reglages = Some(s.dossier.as_ref().map(|d| d.display().to_string()).unwrap_or_default());
                }
            });
            return;
        };
        let en_cours = s.en_cours();
        // not done yet but feasible with the save (the double bar and the filter)
        let possibles: Vec<bool> = cat
            .elements
            .iter()
            .zip(&e.faits)
            .map(|(x, &f)| !f && faisable(x, &e.save))
            .collect();
        // per chapter: (done, feasible, total)
        let mut par_ch = vec![(0usize, 0usize, 0usize); cat.chapitres.len()];
        for ((x, &f), &p) in cat.elements.iter().zip(&e.faits).zip(&possibles) {
            if let Some(c) = par_ch.get_mut(x.chapitre) {
                c.0 += f as usize;
                c.1 += p as usize;
                c.2 += 1;
            }
        }
        let total = e.faits.iter().filter(|&&f| f).count();
        let total_possible = possibles.iter().filter(|&&p| p).count();
        let manque_ici = cat
            .elements
            .iter()
            .zip(&e.faits)
            .filter(|(x, f)| !**f && x.chapitre <= en_cours)
            .count();
        // the areas, in story order; (key, done, total, feasible)
        let mut zones: Vec<(&str, usize, usize, usize)> = vec![];
        for ((x, &f), &p) in cat.elements.iter().zip(&e.faits).zip(&possibles) {
            match zones.iter_mut().find(|z| z.0 == x.zone) {
                Some(z) => {
                    z.1 += f as usize;
                    z.2 += 1;
                    z.3 += p as usize;
                }
                None => zones.push((x.zone.as_str(), f as usize, 1, p as usize)),
            }
        }
        zones.sort_by_key(|z| {
            (
                ORDRE_ZONES
                    .iter()
                    .position(|k| *k == z.0)
                    .unwrap_or(usize::MAX),
                cat.nom_lieu(z.0),
            )
        });
        // the area you are in (location of the save), else the first one with something left
        let ici = zones
            .iter()
            .position(|z| e.lieu.as_deref() == Some(z.0))
            .or_else(|| zones.iter().position(|z| z.1 < z.2))
            .unwrap_or(0);
        // autofocus (area mode only): changing place in the game brings back the area you are in
        if *dernier_lieu != e.lieu {
            if *par_zone && *autofocus {
                *choix = None;
            }
            dernier_lieu.clone_from(&e.lieu);
        }
        let vue = choix.unwrap_or(if *par_zone {
            Vue::Zone(ici)
        } else {
            Vue::Chapitre(en_cours)
        });

        // the launcher's colour stripe
        egui::Panel::top("bande")
            .exact_size(6.0)
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| {
                let r = ui.max_rect();
                let l = r.width() / theme::BANDE.len() as f32;
                for (i, c) in theme::BANDE.iter().enumerate() {
                    let x = r.left() + i as f32 * l;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(x, r.top()),
                            egui::pos2(x + l + 1.0, r.bottom()),
                        ),
                        0.0,
                        *c,
                    );
                }
            });

        // header: the followed game, its counters, the overall progress
        let entete = egui::Frame::new()
            .fill(theme::FOND)
            .inner_margin(egui::Margin::symmetric(20, 12));
        egui::Panel::top("haut")
            .frame(entete)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // the slot followed; a click lists the others to follow one of them, or the most recent again
                    ui.menu_button(
                        RichText::new(nom_slot(&e.chemin)).font(theme::titre(20.0)),
                        |ui| {
                            if ui
                                .selectable_label(
                                    s.slot.is_none(),
                                    t("La plus récente (automatique)", "Most recent (automatic)"),
                                )
                                .clicked()
                            {
                                *slot_choisi = Some(None);
                                ui.close();
                            }
                            ui.separator();
                            for (cle, p, d) in s.emplacements() {
                                let lieu = lieu_du_jeu(&p, cat)
                                    .map(|l| format!(" · {}", cat.nom_lieu(&l)))
                                    .unwrap_or_default();
                                let quand = d
                                    .map(|d| format!(" · {}", texte_date(d)))
                                    .unwrap_or_default();
                                let texte = format!("{}{lieu}{quand}", numero_slot(&p));
                                if ui
                                    .selectable_label(
                                        s.slot.as_deref() == Some(cle.as_str()),
                                        texte,
                                    )
                                    .on_hover_text(p.display().to_string())
                                    .clicked()
                                {
                                    *slot_choisi = Some(Some(cle));
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text(t(
                        "Choisir la sauvegarde suivie",
                        "Choose the save to follow",
                    ));
                    ui.label(
                        RichText::new(format!("{} {}", t("sauvegardée", "saved"), il_y_a(e.quand)))
                            .color(theme::ATTENUE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bouton_reglages(ui)
                            .on_hover_text(t(
                                "Choisir le dossier des sauvegardes et la langue",
                                "Choose the save folder and the language",
                            ))
                            .clicked()
                        {
                            *reglages = Some(
                                s.dossier
                                    .as_ref()
                                    .map(|d| d.display().to_string())
                                    .unwrap_or_default(),
                            );
                        }
                        bandeau_maj(ui, maj);
                        if let Some(l) = &e.lieu {
                            ui.add_space(12.0);
                            ui.label(RichText::new(cat.nom_lieu(l)).font(theme::fort(15.0)));
                            ui.label(RichText::new(t("Lieu", "Location")).color(theme::ATTENUE));
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let pastille = |ui: &mut egui::Ui, nom: &str, valeur: String| {
                        egui::Frame::new()
                            .fill(theme::RELIEF)
                            .stroke(egui::Stroke::new(1.0, theme::BORD_RELIEF))
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(nom).color(theme::ATTENUE));
                                    ui.label(RichText::new(valeur).font(theme::fort(15.0)));
                                });
                            });
                    };
                    pastille(
                        ui,
                        t("Cœurs", "Hearts"),
                        format!(
                            "{}  +{}/4",
                            s.stat("PlayerStatus.MaxLife") / 4,
                            s.stat("PouchData.Obj_Heart_Piece.StockNum")
                        ),
                    );
                    pastille(
                        ui,
                        t("Magie", "Magic"),
                        magie(s.stat("PlayerStatus.MPMax")).to_string(),
                    );
                    pastille(
                        ui,
                        t("Crânes d'or", "Tokens"),
                        s.stat("PouchData.Item_Token_Gold.StockNum").to_string(),
                    );
                    pastille(
                        ui,
                        t("Rubis", "Rupees"),
                        s.stat("PlayerStatus.CurrentRupee").to_string(),
                    );
                });
                ui.add_space(8.0);
                let n = e.faits.len().max(1);
                barre_double(ui, total, total_possible, n, 14.0);
                ui.add_space(4.0);
                // the bar's legend: what is done, what is feasible now, what still waits
                ui.horizontal(|ui| {
                    let point = |ui: &mut egui::Ui, c: Color32, texte: String| {
                        ui.label(RichText::new("■").size(12.0).color(c));
                        ui.label(RichText::new(texte).size(14.0).color(theme::ATTENUE));
                        ui.add_space(10.0);
                    };
                    point(
                        ui,
                        theme::profil(),
                        format!("{} {} ({} %)", total, t("faits", "done"), total * 100 / n),
                    );
                    point(
                        ui,
                        theme::SABLE.gamma_multiply(0.55),
                        format!(
                            "{} {} ({} {})",
                            total_possible,
                            t("faisables maintenant", "feasible now"),
                            t("fait compris :", "with done:"),
                            total + total_possible
                        ),
                    );
                    point(
                        ui,
                        theme::FILET,
                        format!(
                            "{} {} {}",
                            n - total - total_possible,
                            t("pas encore faisables, sur", "not feasible yet, out of"),
                            n
                        ),
                    );
                });
            });

        let colonne = egui::Frame::new()
            .fill(theme::PANNEAU)
            // at the top, the same margin as the centre card's frame: the switch lines up with the top of the card
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 16,
                bottom: 16,
            });
        egui::Panel::left("chapitres")
            .default_size(340.0)
            .resizable(true)
            .frame(colonne)
            .show_separator_line(false)
            .show(ui, |ui| {
                // what was just done, always in view at the bottom of the column (nothing until something is done after opening)
                if !s.recents.is_empty() {
                    egui::Panel::bottom("recents")
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            left: 0,
                            right: 0,
                            top: 8,
                            bottom: 0,
                        }))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t("VIENT D'ÊTRE FAIT", "JUST DONE"))
                                    .font(theme::titre(12.0))
                                    .extra_letter_spacing(1.0)
                                    .color(theme::ATTENUE),
                            );
                            for r in s.recents.iter().rev().take(5) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("✓").color(theme::SAUGE));
                                    ui.label(r.texte(cat));
                                });
                            }
                        });
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // switch with two boxes of the same size
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [86.0, 30.0],
                                egui::Label::new(
                                    RichText::new(t("CLASSER PAR", "SORT BY"))
                                        .font(theme::titre(12.0))
                                        .extra_letter_spacing(1.0)
                                        .color(theme::ATTENUE),
                                ),
                            );
                            ui.add_space(4.0);
                            for (valeur, nom) in
                                [(false, t("Chapitre", "Chapter")), (true, t("Zone", "Area"))]
                            {
                                if ui
                                    .add_sized(
                                        [88.0, 30.0],
                                        egui::Button::new(nom).selected(*par_zone == valeur),
                                    )
                                    .clicked()
                                    && *par_zone != valeur
                                {
                                    *par_zone = valeur;
                                    *choix = None;
                                }
                            }
                        });
                        ui.add_space(10.0);
                        if ligne_menu(
                            ui,
                            vue == Vue::Manque,
                            "",
                            t("Tout ce qui manque jusqu'ici", "Everything missing so far"),
                            manque_ici.to_string(),
                            None,
                        )
                        .clicked()
                        {
                            *choix = Some(Vue::Manque);
                        }
                        // one line per chapter, or per area: (view, label, done, feasible, total, mark)
                        let lignes: Vec<(Vue, &str, usize, usize, usize, &str)> = if *par_zone {
                            zones
                                .iter()
                                .enumerate()
                                .map(|(k, z)| {
                                    (
                                        Vue::Zone(k),
                                        cat.nom_lieu(z.0),
                                        z.1,
                                        z.3,
                                        z.2,
                                        if k == ici { "▶ " } else { "" },
                                    )
                                })
                                .collect()
                        } else {
                            (0..cat.chapitres.len())
                                .map(|i| {
                                    (
                                        Vue::Chapitre(i),
                                        cat.chapitre(i),
                                        par_ch[i].0,
                                        par_ch[i].1,
                                        par_ch[i].2,
                                        if i == en_cours { "▶ " } else { "" },
                                    )
                                })
                                .collect()
                        };
                        for (v, t, a, p, b, ici_ou_en_cours) in lignes {
                            let marque = if !ici_ou_en_cours.is_empty() {
                                ici_ou_en_cours
                            } else if a == b {
                                "✓ "
                            } else {
                                ""
                            };
                            // done / feasible (done included) / total
                            if ligne_menu(
                                ui,
                                vue == v,
                                marque,
                                t,
                                format!("{}/{}/{}", a, a + p, b),
                                Some((a, p, b)),
                            )
                            .clicked()
                            {
                                *choix = Some(v);
                            }
                        }
                        let retour = if *par_zone {
                            t("Revenir à la zone où tu es", "Back to where you are")
                        } else {
                            t(
                                "Revenir au chapitre en cours",
                                "Back to the current chapter",
                            )
                        };
                        if choix.is_some() {
                            ui.add_space(4.0);
                            if ui.button(retour).clicked() {
                                *choix = None;
                            }
                        }
                    });
            });

        // in the centre: a dark rounded card in the green frame, like the launcher's pages
        let cadre = egui::Frame::new().fill(theme::profil()).inner_margin(16);
        egui::CentralPanel::default_margins().frame(cadre).show(ui, |ui| {
            egui::Frame::new().fill(theme::FOND).corner_radius(16).inner_margin(egui::Margin::symmetric(24, 20)).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(
                    RichText::new(match vue {
                        Vue::Manque => format!("{} ({})",
                                    t("Ce qui manque jusqu'au chapitre en cours", "What is missing up to the current chapter"), cat.chapitre(en_cours)),
                        Vue::Chapitre(i) => cat.chapitre(i).to_string(),
                        Vue::Zone(k) => cat.nom_lieu(zones.get(k).map_or("", |z| z.0)).to_string(),
                    })
                    .font(theme::titre(38.0))
                    .extra_letter_spacing(-1.5),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_sized([260.0, 30.0], egui::TextEdit::singleline(filtre).hint_text(t("Chercher un objet, un lieu…", "Search an item, a place…")).align(egui::Align2::LEFT_CENTER));
                    ui.add_space(12.0);
                    ui.checkbox(faisable_seul, t("Seulement ce qui est faisable", "Only what is feasible")).on_hover_text(t("Cache ce qui demande un objet, un chant ou l'âge adulte que la sauvegarde n'a pas encore", "Hides what needs an item, a song or the adult age the save does not have yet"));
                    if vue != Vue::Manque {
                        ui.add_space(12.0);
                        ui.checkbox(tout, t("Montrer aussi ce qui est fait", "Also show what is done"));
                    }
                });
                if *edition && !info.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(info.as_str()).color(theme::MOUTARDE));
                }
                ui.add_space(6.0);
                ui.separator();
                let cherche = filtre.to_lowercase();
                let mut liste: Vec<(&Element, bool)> = cat
                    .elements
                    .iter()
                    .zip(&e.faits)
                    .map(|(x, &f)| (x, f))
                    .filter(|(x, f)| match vue {
                        Vue::Manque => !f && x.chapitre <= en_cours,
                        Vue::Chapitre(i) => x.chapitre == i && (*tout || !f),
                        Vue::Zone(k) => zones.get(k).map(|z| z.0) == Some(x.zone.as_str()) && (*tout || !f),
                    })
                    .filter(|(x, f)| !*faisable_seul || *f || faisable(x, &e.save))
                    .filter(|(x, _)| cherche.is_empty() || [x.nom(), x.texte(), cat.nom_lieu(&x.lieu)].iter().any(|t| t.to_lowercase().contains(&cherche)))
                    .collect();
                // an area: grouped by kind, each kind in the order things unlock (done or feasible first, then chapter, then catalogue order);
                // otherwise per chapter, the story first, then location by location
                let par_genre = matches!(vue, Vue::Zone(_));
                if par_genre {
                    liste.sort_by_key(|(x, f)| (x.rang_genre(), !(*f || faisable(x, &e.save)), x.chapitre));
                } else {
                    liste.sort_by_key(|(x, _)| (x.chapitre, x.lieu != "Story" && x.lieu != "SideQuests", cat.nom_lieu(&x.lieu)));
                }
                let meme_groupe = |a: &Element, b: &Element| if par_genre { a.genre == b.genre } else { a.chapitre == b.chapitre && a.lieu == b.lieu };
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if liste.is_empty() {
                        ui.label(if !cherche.is_empty() { t("Rien ne correspond.", "Nothing matches.") } else if *faisable_seul { t("Rien de faisable ici pour l'instant.", "Nothing feasible here yet.") } else { t("Tout est fait ici.", "Everything is done here.") });
                    }
                    let mut k = 0;
                    while k < liste.len() {
                        let premier = liste[k].0;
                        let (chap, lieu) = (premier.chapitre, premier.lieu.as_str());
                        let fin = liste[k..].iter().position(|(x, _)| !meme_groupe(x, premier)).map_or(liste.len(), |d| k + d);
                        if vue == Vue::Manque && (k == 0 || liste[k - 1].0.chapitre != chap) {
                            ui.add_space(10.0);
                            ui.label(RichText::new(cat.chapitre(chap)).font(theme::titre(19.0)));
                        }
                        // done / feasible (done included) / total
                        let (fait_ici, possible_ici, de_ici) = cat.elements.iter().zip(&e.faits).zip(&possibles).filter(|((x, _), _)| if par_genre { x.zone == premier.zone && x.genre == premier.genre } else { x.chapitre == chap && x.lieu == lieu }).fold((0, 0, 0), |(a, p, b), ((_, &f), &q)| (a + f as usize, p + (f || q) as usize, b + 1));
                        let compte = format!("{}/{}/{}", fait_ici, possible_ici, de_ici);
                        let titre = match vue {
                            Vue::Manque => {
                                format!("{} — {} {}", cat.nom_lieu(lieu), fin - k, t("à faire", "to do"))
                            }
                            Vue::Chapitre(_) => format!("{} — {}", cat.nom_lieu(lieu), compte),
                            Vue::Zone(_) => format!("{} — {}", premier.nom_genre(), compte),
                        };
                        egui::CollapsingHeader::new(RichText::new(titre).font(theme::fort(17.0))).id_salt((chap, lieu, premier.genre.as_str())).default_open(true).show(ui, |ui| {
                            // an item: the label, then how to get it on its own line (readable at a glance next to the game)
                            // to do and feasible: mustard dot; not feasible yet: greyed, with the reason on hover
                            // one card per item, every other one on a lighter ground (like the rows of a spreadsheet)
                            let espace = ui.spacing().item_spacing.y;
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (i, (x, f)) in liste[k..fin].iter().enumerate() {
                                let possible = *f || faisable(x, &e.save);
                                let (puce, couleur) = if *f {
                                    ("✓", theme::SAUGE)
                                } else if possible {
                                    ("●", theme::MOUTARDE)
                                } else {
                                    ("○", theme::FILET)
                                };
                                let carte = egui::Frame::new().fill(if i % 2 == 1 { theme::RELIEF } else { theme::FOND }).corner_radius(6).inner_margin(egui::Margin::symmetric(8, 6));
                                let r = carte.show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = espace;
                                    ui.horizontal(|ui| {
                                    let marque = RichText::new(puce).size(12.0).color(couleur);
                                    if *edition && !*f && possible && !x.effets.is_empty() {
                                        // edit mode: the mark of a line not done but feasible ticks it in the save, giving
                                        // what the game gives (there is no going back)
                                        let b = ui.add_sized([16.0, 20.0], egui::Button::new(marque).frame(false));
                                        if b.on_hover_text(t("Cocher dans la sauvegarde : elle reçoit ce que le jeu donne", "Tick in the save: it gets what the game gives")).clicked() {
                                            *a_cocher = cat.elements.iter().position(|y| std::ptr::eq(y, *x)).map(|k| (k, e.chemin.clone()));
                                        }
                                    } else {
                                        ui.add_sized([16.0, 20.0], egui::Label::new(marque));
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(x.nom()).font(theme::fort(15.0)).color(if *f {
                                            theme::SAUGE
                                        } else if possible {
                                            theme::CREME
                                        } else {
                                            theme::ATTENUE
                                        }));
                                        // reward, conditions, detail: one line each, the first two with a label
                                        let [recompense, conditions, detail] = x.parties();
                                        for (nom, texte) in [(t("Récompense :", "Reward:"), recompense), (t("Conditions :", "Needs:"), conditions)] {
                                            if !texte.is_empty() {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.0;
                                                    ui.label(RichText::new(nom).size(14.0).color(theme::SABLE));
                                                    ui.label(RichText::new(texte).size(14.0).color(theme::ATTENUE));
                                                });
                                            }
                                        }
                                        if !detail.is_empty() {
                                            ui.label(RichText::new(detail).size(14.0).color(theme::ATTENUE));
                                        }
                                    });
                                    });
                                });
                                if !possible {
                                    r.response.on_hover_text(t("Pas encore faisable : il te manque un objet, un chant ou l'âge adulte demandé.", "Not feasible yet: you lack an item, a song or the adult age it needs."));
                                }
                            }
                        });
                        k = fin;
                    }
                });
            });
        });
    }
}

/// Stores the window's place and size (« fenetre » setting) one second after its last move; minimised to
/// the taskbar, nothing changes (its place means nothing).
fn retenir_place(ctx: &egui::Context, fenetre: &mut String, bouge: &mut Option<Instant>) {
    let (exterieur, interieur, contenu, max, reduite) = ctx.input(|i| {
        (
            i.viewport().outer_rect,
            i.viewport().inner_rect,
            i.content_rect(),
            i.viewport().maximized,
            i.viewport().minimized,
        )
    });
    // Wayland tells no window position (both rects are None): keep the size, and 0,0 as the place, which
    // Wayland ignores when the window opens (the compositor places it)
    let (coin, taille) = match (exterieur, interieur) {
        (Some(e), Some(r)) => (e.min, r.size()),
        _ => (egui::Pos2::ZERO, contenu.size()),
    };
    if reduite == Some(true) || (max == Some(true) && fenetre.ends_with(",1")) {
        return; // minimised, or already noted as maximised
    }
    let place = format!(
        "{:.0},{:.0},{:.0},{:.0},{}",
        coin.x,
        coin.y,
        taille.x,
        taille.y,
        (max == Some(true)) as u8
    );
    if place == *fenetre {
        *bouge = None;
        return;
    }
    match bouge {
        None => *bouge = Some(Instant::now()),
        Some(t) if t.elapsed() >= Duration::from_secs(1) => {
            // maximised: keep the previous place (where it will come back), only note « max »
            let place = if max == Some(true) {
                let avant: Vec<&str> = fenetre.split(',').collect();
                if avant.len() >= 4 {
                    format!("{},1", avant[..4].join(","))
                } else {
                    place
                }
            } else {
                place
            };
            if ecrire_reglage("fenetre", &place).is_ok() {
                *fenetre = place;
            }
            *bouge = None;
        }
        Some(_) => {}
    }
}

/// The « Settings » button, with a drawn gear (the fonts' ⚙ is a colour emoji, badly aligned).
fn bouton_reglages(ui: &mut egui::Ui) -> egui::Response {
    // room for the gear: spaces before the word (the button keeps its usual size and hover)
    let r = ui.add(
        egui::Button::new(RichText::new(format!(
            "      {}",
            t("Réglages", "Settings")
        )))
        .min_size(egui::vec2(0.0, 32.0)),
    );
    // gear: a ring and eight teeth, left of the text, in the text colour
    let c = egui::pos2(r.rect.left() + 23.0, r.rect.center().y);
    let p = ui.painter();
    let trait_ = egui::Stroke::new(2.0, theme::CREME);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let d = egui::vec2(a.cos(), a.sin());
        p.line_segment(
            [c + d * 5.5, c + d * 8.0],
            egui::Stroke::new(2.6, theme::CREME),
        );
    }
    p.circle_stroke(c, 5.0, trait_);
    p.circle_filled(c, 1.8, theme::CREME);
    r
}

/// A newer release: its version and a button, « Update » (the Windows program, the AppImage: downloaded, checked,
/// put in place, started again) or « Download » (the release page, for .deb, .rpm or a build).
fn bandeau_maj(ui: &mut egui::Ui, maj: &Arc<Mutex<EtatMaj>>) {
    let etat = maj.lock().map(|e| e.clone()).unwrap_or(EtatMaj::Rien);
    match etat {
        EtatMaj::Rien => return,
        EtatMaj::Dispo(n) => {
            let remplacer = matches!(n.moyen, lenses_of_truth::maj::Moyen::Remplacer(_));
            if ui
                .button(if remplacer {
                    t("Mettre à jour", "Update")
                } else {
                    t("Télécharger", "Download")
                })
                .clicked()
            {
                if remplacer {
                    *maj.lock().unwrap() = EtatMaj::EnCours;
                    let (maj, ctx, n) = (maj.clone(), ui.ctx().clone(), n.clone());
                    std::thread::spawn(move || match lenses_of_truth::maj::appliquer(&n) {
                        Ok(programme) => {
                            let _ = std::process::Command::new(programme).spawn();
                            std::process::exit(0);
                        }
                        Err(e) => {
                            *maj.lock().unwrap() = EtatMaj::Erreur(e);
                            ctx.request_repaint();
                        }
                    });
                } else {
                    lenses_of_truth::maj::ouvrir(&n.page);
                }
            }
            ui.label(
                RichText::new(format!("{} {}", t("Version", "Version"), n.version))
                    .font(theme::fort(15.0))
                    .color(theme::MOUTARDE),
            );
            ui.label(RichText::new(t("disponible :", "available:")).color(theme::ATTENUE));
        }
        EtatMaj::EnCours => {
            ui.spinner();
            ui.label(RichText::new(t("Mise à jour…", "Updating…")).color(theme::ATTENUE));
        }
        EtatMaj::Erreur(e) => {
            ui.label(
                RichText::new(t("Mise à jour impossible", "Update failed")).color(theme::MOUTARDE),
            )
            .on_hover_text(e);
        }
    }
    ui.add_space(12.0);
}

/// The settings window: the save folder (empty = the usual Longshot and launcher folders).
/// `saisie`: Some while it is open; the confirmed choice goes through `a_appliquer` (applied at the next frame).
fn fenetre_reglages(
    ctx: &egui::Context,
    saisie: &mut Option<String>,
    autofocus: &mut bool,
    edition: &mut bool,
    a_appliquer: &mut Option<Option<PathBuf>>,
    message: &str,
    actuel: Option<&std::path::Path>,
) {
    let Some(texte) = saisie else { return };
    let mut ouverte = true;
    let mut fermer = false;
    egui::Window::new(RichText::new(t("Réglages", "Settings")).font(theme::titre(20.0))).open(&mut ouverte).collapsible(false).resizable(false).default_width(560.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::window(&ctx.global_style()).fill(theme::FOND).stroke(egui::Stroke::new(2.0, theme::profil())).inner_margin(24)).show(ctx, |ui| {
        // the language: Auto (the Longshot launcher's, else the system's), French or English; applied at once
        ui.label(RichText::new(t("LANGUE", "LANGUAGE")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        let actuelle = lire_reglage("langue").unwrap_or_else(|| "auto".into());
        ui.horizontal(|ui| {
            for (code, nom) in [("auto", t("Auto (lanceur, sinon système)", "Auto (launcher, else system)")), ("fr", "Français"), ("en", "English")] {
                if ui.add(egui::Button::new(nom).selected(actuelle == code).min_size(egui::vec2(0.0, 30.0))).clicked() && actuelle != code {
                    let _ = ecrire_reglage("langue", if code == "auto" { "" } else { code });
                    appliquer_langue();
                }
            }
        });
        ui.add_space(18.0);
        ui.label(RichText::new(t("ZONES", "AREAS")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        if ui
            .checkbox(autofocus, t("Suivre la zone où tu es (classement par zone seulement)", "Follow the area you are in (sorting by area only)"))
            .on_hover_text(t("Quand tu changes de zone en jeu, la liste y revient d'elle-même.", "When you change area in the game, the list jumps to it."))
            .changed()
        {
            let _ = ecrire_reglage("autofocus", if *autofocus { "1" } else { "" });
        }
        ui.add_space(18.0);
        // edit mode: off by default, the window stays read only
        ui.label(RichText::new(t("MODIFIER LA SAUVEGARDE", "CHANGE THE SAVE")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        if ui
            .checkbox(edition, t("Un clic sur la marque d'une ligne faisable la coche dans la sauvegarde", "A click on a feasible line's mark ticks it in the save"))
            .on_hover_text(t("Seulement jeu fermé. Cocher une ligne fait ce que le jeu ferait : la récompense ou le contenu donné, et ce qui en dépend avance. Pas de retour arrière. Une copie de la sauvegarde d'avant est gardée à chaque fois, dans le dossier lenses-of-truth-copies à côté des réglages.", "Only with the game closed. Ticking a line does what the game would: the reward or content is given, and what depends on it moves on. There is no going back. A copy of the save from before is kept each time, in the lenses-of-truth-copies folder next to the settings."))
            .changed()
        {
            let _ = ecrire_reglage("edition", if *edition { "1" } else { "" });
        }
        ui.add_space(18.0);
        // updates: one look at GitHub at start (on unless the « maj=non » setting turns it off)
        ui.label(RichText::new(t("MISES À JOUR", "UPDATES")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        let mut chercher = lire_reglage("maj").as_deref() != Some("non");
        if ui
            .checkbox(&mut chercher, t("Chercher une nouvelle version au démarrage", "Look for a new version at start"))
            .on_hover_text(t("Une seule demande à GitHub, à l'ouverture de la fenêtre.", "A single request to GitHub, when the window opens."))
            .changed()
        {
            let _ = ecrire_reglage("maj", if chercher { "" } else { "non" });
        }
        ui.add_space(18.0);
        ui.label(RichText::new(t("DOSSIER DES SAUVEGARDES", "SAVE FOLDER")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        ui.label(
            RichText::new(match actuel {
                Some(d) => format!("{} {}", t("Actuellement :", "Now:"), d.display()),
                None if cfg!(windows) => t("Actuellement : détection automatique (%APPDATA%\\Longshot et les profils du lanceur)", "Now: found on its own (%APPDATA%\\Longshot and the launcher's profiles)").into(),
                None => t("Actuellement : détection automatique (~/.local/share/longshot et les profils du lanceur)", "Now: found on its own (~/.local/share/longshot and the launcher's profiles)").into(),
            })
            .color(theme::ATTENUE),
        );
        ui.add_space(8.0);
        let exemple = if cfg!(windows) {
            t("Ex. : C:\\Jeux\\LongshotLauncher\\profiles\\default\\saves", "E.g. C:\\Games\\LongshotLauncher\\profiles\\default\\saves")
        } else {
            t("Ex. : /home/moi/.local/share/longshot/profiles/default/saves", "E.g. /home/me/.local/share/longshot/profiles/default/saves")
        };
        ui.add_sized([520.0, 30.0], egui::TextEdit::singleline(texte).hint_text(exemple).align(egui::Align2::LEFT_CENTER));
        let chemin = PathBuf::from(texte.trim());
        let trouvees = if texte.trim().is_empty() { 0 } else { progress_dans(&chemin).len() };
        ui.add_space(4.0);
        ui.label(
            RichText::new(if texte.trim().is_empty() {
                t("Colle le chemin du dossier où sont tes sauvegardes (celui qui contient « save » ou les dossiers slot_…).", "Paste the path of the folder that holds your saves (the one with « save » or the slot_… folders).").to_string()
            } else if trouvees == 0 {
                t("Aucune sauvegarde (progress.sav dans un dossier slot_…) trouvée dans ce dossier.", "No save (progress.sav in a slot_… folder) in this folder.").to_string()
            } else {
                if anglais() { format!("{} slot{} found in this folder.", trouvees, if trouvees > 1 { "s" } else { "" }) } else { format!("{} emplacement{} trouvé{} dans ce dossier.", trouvees, if trouvees > 1 { "s" } else { "" }, if trouvees > 1 { "s" } else { "" }) }
            })
            .size(14.0)
            .color(if trouvees > 0 { theme::SAUGE } else { theme::ATTENUE }),
        );
        if !message.is_empty() {
            ui.label(RichText::new(message).size(14.0).color(theme::MOUTARDE));
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(trouvees > 0, egui::Button::new(t("Utiliser ce dossier", "Use this folder"))).clicked() {
                *a_appliquer = Some(Some(chemin));
                fermer = true;
            }
            if ui.button(t("Détection automatique", "Find it on its own")).clicked() {
                *a_appliquer = Some(None);
                fermer = true;
            }
        });
    });
    if !ouverte || fermer {
        *saisie = None;
    }
}

/// A double progress bar: in front, what is done (profile colour, sage when all is done); behind,
/// longer, what is done or feasible now (sand); the rest of the track, what is not feasible yet.
fn barre_double(ui: &mut egui::Ui, faits: usize, faisables: usize, total: usize, hauteur: f32) {
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), hauteur),
        egui::Sense::hover(),
    );
    let p = ui.painter();
    let arrondi = hauteur / 2.0;
    let part = |n: usize| {
        egui::Rect::from_min_size(
            r.min,
            egui::vec2(r.width() * n as f32 / total.max(1) as f32, hauteur),
        )
    };
    p.rect_filled(r, arrondi, theme::PUITS);
    if faisables > 0 {
        p.rect_filled(
            part(faits + faisables),
            arrondi,
            theme::SABLE.gamma_multiply(0.55),
        );
    }
    if faits > 0 {
        p.rect_filled(
            part(faits),
            arrondi,
            if faits == total {
                theme::SAUGE
            } else {
                theme::profil()
            },
        );
    }
}

/// A line of the left column, like the launcher's settings menu: brown background and amber dot when it is
/// chosen, the count on the right, a thin double bar below (`part` = done, feasible not done yet, total).
fn ligne_menu(
    ui: &mut egui::Ui,
    choisi: bool,
    marque: &str,
    titre: &str,
    compte: String,
    part: Option<(usize, usize, usize)>,
) -> egui::Response {
    let fini = part.is_some_and(|(a, _, b)| a == b);
    let fond = if choisi {
        theme::CHOISI
    } else {
        Color32::TRANSPARENT
    };
    let r = egui::Frame::new()
        .fill(fond)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").size(8.0).color(if choisi {
                    theme::MOUTARDE
                } else {
                    theme::FILET
                }));
                // the count first, on the right; the title takes the rest of the room and is cut (« … ») if too long
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(compte).color(if fini {
                        theme::SAUGE
                    } else {
                        theme::ATTENUE
                    }));
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}{}", marque, titre))
                                    .font(theme::fort(15.0)),
                            )
                            .truncate(),
                        );
                    });
                });
            });
            if let Some((a, p, b)) = part {
                barre_double(ui, a, p, b, 5.0);
            }
        });
    ui.add_space(2.0);
    ui.interact(
        r.response.rect,
        r.response.id.with("clic"),
        egui::Sense::click(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Run as an AppImage ($APPIMAGE: the file's path), the window's icon on Wayland comes from a menu entry matching its
/// app id, which a bare AppImage does not install: write it (Exec = this AppImage) and the icon in the user's
/// ~/.local/share, again when the AppImage has moved. Nothing elsewhere, nothing on failure.
fn integrer_appimage() {
    let Some(appimage) = std::env::var_os("APPIMAGE").filter(|_| !cfg!(windows)) else {
        return;
    };
    let Some(donnees) = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    else {
        return;
    };
    let chemin = appimage.to_string_lossy();
    let exec = chemin
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    let entree = include_str!("../assets/lenses-of-truth.desktop")
        .lines()
        .map(|l| {
            if l.starts_with("Exec=") {
                format!("Exec=\"{}\"", exec)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let fichiers: [(PathBuf, &[u8]); 2] = [
        (
            donnees.join("applications/lenses-of-truth.desktop"),
            entree.as_bytes(),
        ),
        (
            donnees.join("icons/hicolor/256x256/apps/lenses-of-truth.png"),
            include_bytes!("../assets/icone.png"),
        ),
    ];
    for (f, contenu) in fichiers {
        if std::fs::read(&f).ok().as_deref() != Some(contenu) {
            let _ = f
                .parent()
                .map(std::fs::create_dir_all)
                .and_then(|r| r.ok())
                .map(|_| std::fs::write(&f, contenu));
        }
    }
}

fn main() -> eframe::Result {
    integrer_appimage();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let valeur = |nom: &str| {
        args.iter()
            .position(|a| a == nom)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
    };
    appliquer_langue();
    let (suivi, erreur) = match charger_catalogue(valeur("--catalogue")) {
        Ok(c) => (Some(Suivi::new(c, valeur("--save"))), String::new()),
        Err(e) => (None, e),
    };
    let appli = Appli {
        suivi,
        erreur,
        par_zone: args.iter().any(|a| a == "--par-zone"),
        choix: None,
        tout: false,
        faisable_seul: false,
        filtre: String::new(),
        relu: None,
        reglages: args.iter().any(|a| a == "--reglages").then(String::new),
        a_appliquer: None,
        slot_choisi: None,
        message: String::new(),
        fenetre: lire_reglage("fenetre").unwrap_or_default(),
        fenetre_bouge: None,
        autofocus: lire_reglage("autofocus").is_some_and(|v| v == "1"),
        dernier_lieu: None,
        maj: Arc::new(Mutex::new(EtatMaj::Rien)),
        edition: lire_reglage("edition").is_some_and(|v| v == "1"),
        a_cocher: None,
        info: String::new(),
    };
    // after an update, the previous files go; then one look at GitHub, in the background (a failure says nothing)
    lenses_of_truth::maj::nettoyer();
    if lire_reglage("maj").as_deref() != Some("non") {
        let maj = appli.maj.clone();
        std::thread::spawn(move || {
            if let Ok(Some(n)) = lenses_of_truth::maj::chercher() {
                *maj.lock().unwrap() = EtatMaj::Dispo(n);
            }
        });
    }
    // the window comes back where it was (« fenetre=x,y,width,height[,max] » setting), else default size
    let place: Vec<f32> = appli
        .fenetre
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    let mut vue = egui::ViewportBuilder::default()
        .with_title("Lenses of Truth")
        .with_app_id("lenses-of-truth") // Wayland: ties the window to lenses-of-truth.desktop (its icon)
        .with_inner_size([1150.0, 800.0])
        .with_min_inner_size([640.0, 420.0]);
    if let [x, y, l, h, ..] = place[..] {
        vue = vue
            .with_position([x, y])
            .with_inner_size([l.max(640.0), h.max(420.0)]);
        if place.get(4) == Some(&1.0) {
            vue = vue.with_maximized(true);
        }
    }
    let options = eframe::NativeOptions {
        viewport: vue.with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icone.png"))
                .unwrap_or_default(),
        ),
        ..Default::default()
    };
    eframe::run_native(
        "Lenses of Truth",
        options,
        Box::new(|cc| {
            theme::appliquer(&cc.egui_ctx, couleur_profil());
            Ok(Box::new(appli))
        }),
    )
}
