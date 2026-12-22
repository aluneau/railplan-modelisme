//! "Commander" window: the parts list as a shopping list, with search links
//! and a ready-made request for an AI shopping assistant.

use super::ToastKind;
use super::{RailApp, plural};
use crate::fonts::bold;
use crate::library::describe;
use egui::{RichText, Ui};
use model::BomLine;
use model::shelf::{Shelf, needed};

/// What to type in a shop's search box for one line.
pub fn query(b: &BomLine) -> String {
    if b.is_flex() {
        return lang::trf!("voie flexible {}", "flexible track {}", b.scale.replace("HO", "H0"));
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
        (lang::tr!("Comparer les prix", "Compare prices"), format!("https://www.google.com/search?tbm=shop&q={e}")),
        ("eBay", lang::trf!("https://www.ebay.fr/sch/i.html?_nkw={e}", "https://www.ebay.com/sch/i.html?_nkw={e}")),
        ("Amazon", lang::trf!("https://www.amazon.fr/s?k={e}", "https://www.amazon.com/s?k={e}")),
    ]
}

/// What a line takes, in words.
fn quantity(b: &BomLine) -> String {
    if b.is_flex() {
        lang::trf!("{} × 90 cm ({} m)", "{} × 90 cm ({} m)", needed(b), crate::library::fr(b.length / 1000.0, 2))
    } else if b.is_handlaid() {
        lang::trf!("{} à construire", "{} to build", b.count)
    } else {
        b.count.to_string()
    }
}

/// Request to paste into an AI assistant that can browse the web.
pub fn assistant_prompt(bom: &[BomLine], owned: &Shelf, layout_name: &str) -> String {
    let mut s = lang::trf!(
        "Je construis un réseau de train miniature (« {layout_name} »). Voici la liste des pièces à acheter :\n\n",
        "I am building a model railway (“{layout_name}”). Here are the parts to buy:\n\n"
    );
    for b in bom.iter().filter(|b| owned.missing(b) > 0) {
        let q = owned.missing(b);
        if b.is_flex() {
            s += &lang::trf!("- {q} × 90 cm de voie flexible\n", "- {q} × 90 cm of flexible track\n");
        } else {
            s += &format!("- {q} × {} {} ({})\n", model::system_name(&b.system), b.article, describe(&b.description));
        }
    }
    s += lang::tr!(
        "\nPeux-tu :\n\
          1. chercher ces articles chez plusieurs revendeurs en France et en Europe (neufs, référence exacte) ;\n\
          2. comparer le prix total, frais de port compris, en privilégiant un seul magasin pour tout le panier ;\n\
          3. me présenter les 2 ou 3 meilleures options dans un tableau (magasin, total, délai, articles manquants) ;\n\
          4. si je te le demande, remplir le panier du magasin choisi.\n\n\
          Important : ne valide jamais la commande et ne saisis aucune information de paiement. \
          Arrête-toi au panier et laisse-moi le vérifier et payer moi-même.\n",
        "\nCan you:\n\n1. look for these articles at several shops in Europe (new, exact article \
number);\n\n2. compare the total price, shipping included, preferring a single shop for the \
whole basket;\n\n3. show me the 2 or 3 best options in a table (shop, total, delivery time, \
missing articles);\n\n4. if I ask you to, fill the basket of the shop I \
choose.\n\n\nImportant: never confirm the order and never type any payment details. Stop at \
the basket and let me check it and pay myself.\n"
    );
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
        egui::Window::new(lang::tr!("Commander les pièces", "Order the parts"))
            .open(&mut open)
            .collapsible(false)
            .default_width(620.0)
            .default_height(480.0)
            .show(ctx, |ui: &mut Ui| {
                if a.bom.is_empty() {
                    ui.label(
                        RichText::new(lang::tr!(
                            "La liste est vide : posez d'abord de la voie.",
                            "The list is empty: lay some track first."
                        ))
                        .color(pal.text_weak),
                    );
                    return;
                }
                let items: usize = a.bom.iter().map(|b| self.settings.owned.missing(b)).sum();
                let kinds = a.bom.iter().filter(|b| self.settings.owned.missing(b) > 0).count();
                let buildable = a.bom.iter().any(|b| needed(b) > 0);
                ui.horizontal(|ui| {
                    if items == 0 && buildable {
                        ui.label(bold(lang::tr!(
                            "Vous avez déjà tout ce qu'il faut.",
                            "You already have everything you need."
                        )));
                    } else {
                        ui.label(lang::trf!(
                            "{items} pièce{} à acheter · {kinds} référence{}",
                            "{items} piece{} to buy · {kinds} article{}",
                            plural(items),
                            plural(kinds)
                        ));
                    }
                    if ui.button(lang::tr!("Mes voies…", "My track…")).clicked() {
                        self.shelf.open = true;
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    egui::Grid::new("order").num_columns(7).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(bold(lang::tr!("Il faut", "Needed")));
                        ui.label(bold(lang::tr!("J'ai", "I have")));
                        ui.label(bold(lang::tr!("Acheter", "Buy")));
                        ui.label(bold(lang::tr!("Référence", "Article")));
                        ui.label(bold(lang::tr!("Désignation", "Description")));
                        ui.label(bold(lang::tr!("Prix", "Price")));
                        ui.label(bold(lang::tr!("Rechercher", "Search")));
                        ui.end_row();
                        for b in &a.bom {
                            ui.label(quantity(b));
                            if b.is_handlaid() {
                                ui.label("");
                                ui.label("");
                            } else {
                                let mut have = self.settings.owned.count(b);
                                let field = crate::library::num(&mut have).range(0..=9999).speed(0.1);
                                if ui
                                    .add(field)
                                    .on_hover_text(lang::tr!(
                                        "Ce que vous possédez déjà, retenu pour tous vos réseaux",
                                        "What you already own, remembered for all your layouts"
                                    ))
                                    .changed()
                                {
                                    self.settings.owned.set(b, have);
                                }
                                match self.settings.owned.missing(b) {
                                    0 => ui.label(RichText::new("✔").color(pal.ok)),
                                    n => ui.label(bold(n.to_string())),
                                };
                            }
                            ui.label(RichText::new(if b.is_flex() { "—" } else { &b.article }).monospace());
                            ui.label(if b.is_flex() {
                                lang::tr!("Voie flexible", "Flexible track").to_owned()
                            } else {
                                describe(&b.description)
                            });
                            if b.is_handlaid() {
                                ui.label("");
                                ui.label(
                                    RichText::new(lang::tr!("fait main", "hand-laid")).small().color(pal.text_weak),
                                );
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
                let lines: Vec<(String, usize)> = a
                    .bom
                    .iter()
                    .map(|b| (b.def.clone(), self.settings.owned.missing(b)))
                    .filter(|(_, n)| *n > 0)
                    .collect();
                self.total_label(ui, &lines);
                ui.add_space(6.0);
                ui.add_enabled_ui(items > 0, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(lang::tr!("Copier la liste", "Copy the list")).clicked() {
                            let mut t = String::from(lang::tr!(
                                "Quantité\tRéférence\tDésignation\n",
                                "Quantity\tArticle\tDescription\n"
                            ));
                            for b in a.bom.iter().filter(|b| self.settings.owned.missing(b) > 0) {
                                let q = self.settings.owned.missing(b);
                                t += &format!("{q}\t{}\t{}\n", b.article, describe(&b.description));
                            }
                            ui.ctx().copy_text(t);
                            self.notify(
                                lang::tr!(
                                    "Liste copiée : collez-la où vous voulez",
                                    "List copied: paste it wherever you like"
                                ),
                                ToastKind::Success,
                            );
                        }
                        if ui
                            .button(lang::tr!(
                                "Copier une demande pour un assistant IA",
                                "Copy a request for an AI assistant"
                            ))
                            .on_hover_text(lang::tr!(
                                "À coller dans Claude ou un autre assistant qui peut naviguer sur le web",
                                "To paste into Claude or another assistant that can browse the web"
                            ))
                            .clicked()
                        {
                            ui.ctx().copy_text(assistant_prompt(&a.bom, &self.settings.owned, &name));
                            self.notify(
                                lang::tr!(
                                    "Demande copiée : collez-la dans votre assistant",
                                    "Request copied: paste it into your assistant"
                                ),
                                ToastKind::Success,
                            );
                        }
                        if ui
                            .button(lang::tr!("Tout est acheté", "All bought"))
                            .on_hover_text(lang::tr!(
                                "Ajoute à vos voies ce qui manquait",
                                "Adds what was missing to your track"
                            ))
                            .clicked()
                        {
                            let n = self.settings.owned.receive(&a.bom);
                            self.notify(
                                lang::trf!(
                                    "{n} pièce{0} ajoutée{0} à vos voies",
                                    "{n} piece{0} added to your track",
                                    plural(n)
                                ),
                                ToastKind::Success,
                            );
                        }
                    })
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(lang::tr!(
                        "L'assistant peut comparer les prix et préparer le panier ; il s'arrête avant le paiement, \
                         c'est vous qui validez la commande. Avec le serveur MCP de railplan, il lit la liste \
                         directement (outil « shopping_list »), mais sans tenir compte de vos voies.",
                        "The assistant can compare prices and fill the basket; it stops before payment, you place the \
order. With railplan's MCP server, it reads the list directly (tool “shopping_list”), but \
knows nothing of the track you own."
                    ))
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
        assert_eq!(needed(&flex), 3, "1.95 m → three 90 cm lengths");
        let p = assistant_prompt(&[line("Trix C-Track", "62188", 4, 0.0), flex], &Shelf::default(), "Mon réseau");
        assert!(p.contains("4 × Trix C-Track 62188"));
        assert!(p.contains("ne valide jamais la commande"));
    }
}
