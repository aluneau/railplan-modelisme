//! "Commander" window: the parts list as a shopping list, with search links
//! and a ready-made request for an AI shopping assistant.

use super::ToastKind;
use super::{RailApp, plural};
use crate::fonts::bold;
use crate::library::describe_fr;
use egui::{RichText, Ui};
use model::BomLine;

/// Flex track is sold in lengths; H0 flex is typically 90 cm.
const FLEX_PIECE_MM: f64 = 900.0;

/// What to type in a shop's search box for one line.
pub fn query(b: &BomLine) -> String {
    if b.is_flex() {
        return format!("voie flexible {}", b.scale.replace("HO", "H0"));
    }
    let brand = b.system.split_whitespace().next().unwrap_or("");
    format!("{brand} {}", b.article).trim().to_owned()
}

fn encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Search pages where the article can be found (generic sites only).
pub fn search_links(q: &str) -> [(&'static str, String); 3] {
    let e = encode(q);
    [
        ("Comparer les prix", format!("https://www.google.com/search?tbm=shop&q={e}")),
        ("eBay", format!("https://www.ebay.fr/sch/i.html?_nkw={e}")),
        ("Amazon", format!("https://www.amazon.fr/s?k={e}")),
    ]
}

/// Quantity to buy: pieces, or lengths of flex track.
pub fn quantity(b: &BomLine) -> (usize, String) {
    if b.is_flex() {
        let n = (b.length / FLEX_PIECE_MM).ceil().max(1.0) as usize;
        (n, format!("{n} × 90 cm ({} m posés)", crate::library::fr(b.length / 1000.0, 2)))
    } else if b.is_handlaid() {
        (0, format!("{} à construire", b.count))
    } else {
        (b.count, format!("{}", b.count))
    }
}

/// Request to paste into an AI assistant that can browse the web.
pub fn assistant_prompt(bom: &[BomLine], layout_name: &str) -> String {
    let mut s = format!(
        "Je construis un réseau de train miniature (« {layout_name} »). Voici la liste des pièces à acheter :\n\n"
    );
    for b in bom.iter().filter(|b| !b.is_handlaid()) {
        let (_, q) = quantity(b);
        if b.is_flex() {
            s += &format!("- {q} de voie flexible\n");
        } else {
            s += &format!("- {q} × {} {} ({})\n", b.system, b.article, describe_fr(&b.description));
        }
    }
    s += "\nPeux-tu :\n\
          1. chercher ces articles chez plusieurs revendeurs en France et en Europe (neufs, référence exacte) ;\n\
          2. comparer le prix total, frais de port compris, en privilégiant un seul magasin pour tout le panier ;\n\
          3. me présenter les 2 ou 3 meilleures options dans un tableau (magasin, total, délai, articles manquants) ;\n\
          4. si je te le demande, remplir le panier du magasin choisi.\n\n\
          Important : ne valide jamais la commande et ne saisis aucune information de paiement. \
          Arrête-toi au panier et laisse-moi le vérifier et payer moi-même.\n";
    s
}

impl RailApp {
    pub(super) fn order_window(&mut self, ctx: &egui::Context) {
        if !self.show_order {
            return;
        }
        let pal = self.pal;
        let a = self.analysis().clone();
        let name = self.layout.name.clone();
        let mut open = true;
        egui::Window::new("Commander les pièces")
            .open(&mut open)
            .collapsible(false)
            .default_width(620.0)
            .default_height(480.0)
            .show(ctx, |ui: &mut Ui| {
                if a.bom.is_empty() {
                    ui.label(RichText::new("La liste est vide : posez d'abord de la voie.").color(pal.text_weak));
                    return;
                }
                let items: usize = a.bom.iter().map(|b| quantity(b).0).sum();
                ui.label(format!(
                    "{items} article{} à acheter · {} référence{}",
                    plural(items),
                    a.bom.len(),
                    plural(a.bom.len())
                ));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    egui::Grid::new("order").num_columns(5).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(bold("Qté"));
                        ui.label(bold("Référence"));
                        ui.label(bold("Désignation"));
                        ui.label(bold("Prix"));
                        ui.label(bold("Rechercher"));
                        ui.end_row();
                        for b in &a.bom {
                            let (_, q) = quantity(b);
                            ui.label(bold(q));
                            ui.label(RichText::new(if b.is_flex() { "—" } else { &b.article }).monospace());
                            ui.label(if b.is_flex() {
                                "Voie flexible".to_owned()
                            } else {
                                describe_fr(&b.description)
                            });
                            if b.is_handlaid() {
                                ui.label("");
                                ui.label(RichText::new("fait main").small().color(pal.text_weak));
                                ui.end_row();
                                continue;
                            }
                            self.price_field(ui, &b.def);
                            ui.horizontal(|ui| {
                                for (label, url) in search_links(&query(b)) {
                                    ui.hyperlink_to(label, url);
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
                ui.add_space(6.0);
                let lines: Vec<(String, usize)> = a.bom.iter().map(|b| (b.def.clone(), quantity(b).0)).collect();
                self.total_label(ui, &lines);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Copier la liste").clicked() {
                        let mut t = String::from("Quantité\tRéférence\tDésignation\n");
                        for b in &a.bom {
                            let (_, q) = quantity(b);
                            t += &format!("{q}\t{}\t{}\n", b.article, describe_fr(&b.description));
                        }
                        ui.ctx().copy_text(t);
                        self.notify("Liste copiée : collez-la où vous voulez", ToastKind::Success);
                    }
                    if ui
                        .button("Copier une demande pour un assistant IA")
                        .on_hover_text("À coller dans Claude ou un autre assistant qui peut naviguer sur le web")
                        .clicked()
                    {
                        ui.ctx().copy_text(assistant_prompt(&a.bom, &name));
                        self.notify("Demande copiée : collez-la dans votre assistant", ToastKind::Success);
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "L'assistant peut comparer les prix et préparer le panier ; il s'arrête avant le paiement, \
                         c'est vous qui validez la commande. Avec le serveur MCP de railplan, il lit la liste \
                         directement (outil « shopping_list »).",
                    )
                    .small()
                    .color(pal.text_weak),
                );
            });
        if !open {
            self.show_order = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::PartKind;

    fn line(system: &str, article: &str, count: usize, length: f64) -> BomLine {
        BomLine {
            def: format!("{system}/{article}"),
            system: system.into(),
            article: article.into(),
            scale: "HO".into(),
            description: "Straight 188.3mm".into(),
            kind: PartKind::Straight,
            count,
            length,
        }
    }

    #[test]
    fn queries_and_links() {
        let b = line("Trix C-Track", "62188", 4, 753.2);
        assert_eq!(query(&b), "Trix 62188");
        let links = search_links(&query(&b));
        assert!(links.iter().all(|(_, u)| u.starts_with("https://") && u.contains("Trix+62188")));
        assert_eq!(encode("é&x"), "%C3%A9%26x");
    }

    #[test]
    fn flex_is_bought_by_length_and_the_prompt_forbids_paying() {
        let flex = line(model::FLEX_SYSTEM, "", 3, 1950.0);
        assert_eq!(quantity(&flex).0, 3, "1.95 m → three 90 cm lengths");
        let p = assistant_prompt(&[line("Trix C-Track", "62188", 4, 0.0), flex], "Mon réseau");
        assert!(p.contains("4 × Trix C-Track 62188"));
        assert!(p.contains("ne valide jamais la commande"));
    }
}
