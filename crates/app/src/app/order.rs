//! "Commander" window: the parts list as a shopping list, with search links
//! and a ready-made request for an AI shopping assistant.

use super::ToastKind;
use super::{RailApp, plural};
use crate::fonts::bold;
use crate::library::describe;
use egui::{RichText, Ui};
use model::BomLine;

/// Flex track is sold in lengths; H0 flex is typically 90 cm.
const FLEX_PIECE_MM: f64 = 900.0;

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

/// Quantity to buy: pieces, or lengths of flex track.
pub fn quantity(b: &BomLine) -> (usize, String) {
    if b.is_flex() {
        let n = (b.length / FLEX_PIECE_MM).ceil().max(1.0) as usize;
        (n, lang::trf!("{n} × 90 cm ({} m posés)", "{n} × 90 cm ({} m laid)", crate::library::fr(b.length / 1000.0, 2)))
    } else if b.is_handlaid() {
        (0, lang::trf!("{} à construire", "{} to build", b.count))
    } else {
        (b.count, format!("{}", b.count))
    }
}

/// Request to paste into an AI assistant that can browse the web.
pub fn assistant_prompt(bom: &[BomLine], layout_name: &str) -> String {
    let mut s = lang::trf!(
        "Je construis un réseau de train miniature (« {layout_name} »). Voici la liste des pièces à acheter :\n\n",
        "I am building a model railway (“{layout_name}”). Here are the parts to buy:\n\n"
    );
    for b in bom.iter().filter(|b| !b.is_handlaid()) {
        let (_, q) = quantity(b);
        if b.is_flex() {
            s += &lang::trf!("- {q} de voie flexible\n", "- {q} of flexible track\n");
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
                let items: usize = a.bom.iter().map(|b| quantity(b).0).sum();
                ui.label(lang::trf!(
                    "{items} article{} à acheter · {} référence{}",
                    "{items} article{} to buy · {} item{}",
                    plural(items),
                    a.bom.len(),
                    plural(a.bom.len())
                ));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    egui::Grid::new("order").num_columns(5).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(bold(lang::tr!("Qté", "Qty")));
                        ui.label(bold(lang::tr!("Référence", "Article")));
                        ui.label(bold(lang::tr!("Désignation", "Description")));
                        ui.label(bold(lang::tr!("Prix", "Price")));
                        ui.label(bold(lang::tr!("Rechercher", "Search")));
                        ui.end_row();
                        for b in &a.bom {
                            let (_, q) = quantity(b);
                            ui.label(bold(q));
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
                let lines: Vec<(String, usize)> = a.bom.iter().map(|b| (b.def.clone(), quantity(b).0)).collect();
                self.total_label(ui, &lines);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(lang::tr!("Copier la liste", "Copy the list")).clicked() {
                        let mut t = String::from(lang::tr!(
                            "Quantité\tRéférence\tDésignation\n",
                            "Quantity\tArticle\tDescription\n"
                        ));
                        for b in &a.bom {
                            let (_, q) = quantity(b);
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
                        ui.ctx().copy_text(assistant_prompt(&a.bom, &name));
                        self.notify(
                            lang::tr!(
                                "Demande copiée : collez-la dans votre assistant",
                                "Request copied: paste it into your assistant"
                            ),
                            ToastKind::Success,
                        );
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(lang::tr!(
                        "L'assistant peut comparer les prix et préparer le panier ; il s'arrête avant le paiement, \
                         c'est vous qui validez la commande. Avec le serveur MCP de railplan, il lit la liste \
                         directement (outil « shopping_list »).",
                        "The assistant can compare prices and fill the basket; it stops before payment, you place the \
order. With railplan's MCP server, it reads the list directly (tool “shopping_list”)."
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
        assert_eq!(quantity(&flex).0, 3, "1.95 m → three 90 cm lengths");
        let p = assistant_prompt(&[line("Trix C-Track", "62188", 4, 0.0), flex], "Mon réseau");
        assert!(p.contains("4 × Trix C-Track 62188"));
        assert!(p.contains("ne valide jamais la commande"));
    }
}
