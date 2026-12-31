//! The track the user already owns, kept across layouts.

use crate::BomLine;
use crate::stock::{quote, split_rows};
use catalog::PartDef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Flexible track is sold in lengths; H0 flex is typically 90 cm.
pub const FLEX_PIECE_MM: f64 = 900.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Owned {
    /// Pieces, or 90 cm lengths of flexible track.
    pub count: usize,
    pub system: String,
    pub article: String,
    pub description: String,
}

impl Owned {
    pub fn is_flex(&self) -> bool {
        self.system == crate::FLEX_SYSTEM
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shelf {
    pub items: BTreeMap<String, Owned>,
}

/// Pieces a layout takes, or lengths of flexible track. Nothing for what is built by hand.
pub fn needed(b: &BomLine) -> usize {
    if b.is_flex() {
        (b.length / FLEX_PIECE_MM).ceil().max(1.0) as usize
    } else if b.is_handlaid() {
        0
    } else {
        b.count
    }
}

impl Shelf {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn total(&self) -> usize {
        self.items.values().map(|o| o.count).sum()
    }

    pub fn count(&self, b: &BomLine) -> usize {
        self.items.get(&b.key()).map_or(0, |o| o.count)
    }

    /// What is left to buy for a line of the parts list.
    pub fn missing(&self, b: &BomLine) -> usize {
        needed(b).saturating_sub(self.count(b))
    }

    pub fn set(&mut self, b: &BomLine, count: usize) {
        if count == 0 {
            self.items.remove(&b.key());
        } else {
            let (system, article) = (b.system.clone(), b.article.clone());
            self.items.insert(b.key(), Owned { count, system, article, description: b.description.clone() });
        }
    }

    /// One more piece of a catalogue.
    pub fn add(&mut self, def: &PartDef, count: usize) {
        self.items.entry(def.id.clone()).or_insert_with(|| owned(def)).count += count;
    }

    /// The missing pieces have been bought.
    pub fn receive(&mut self, bom: &[BomLine]) -> usize {
        let mut n = 0;
        for b in bom {
            let more = self.missing(b);
            if more > 0 {
                self.set(b, self.count(b) + more);
                n += more;
            }
        }
        n
    }

    pub fn to_csv(&self) -> String {
        let head = lang::tr!(
            ["Quantité", "Système", "Référence", "Désignation", "Identifiant"],
            ["Quantity", "System", "Article", "Description", "Identifier"],
            ["Anzahl", "System", "Artikelnummer", "Bezeichnung", "Kennung"]
        );
        let mut out = format!("\u{feff}{}\r\n", head.join(";"));
        for (id, o) in &self.items {
            let row = [&o.count.to_string(), &o.system, &o.article, &o.description, id].map(|f| quote(f));
            out += &row.join(";");
            out += "\r\n";
        }
        out
    }

    /// Take the quantities of a CSV file: ours, or any with a quantity and an article number, which
    /// is then looked for with `find`. A quantity replaces the one known, so that reading a file twice
    /// changes nothing. Returns how many articles were read, and the ones not found.
    pub fn import_csv(
        &mut self,
        text: &str,
        mut find: impl FnMut(&str) -> Option<PartDef>,
    ) -> Result<(usize, Vec<String>), String> {
        let text = text.trim_start_matches('\u{feff}');
        let first = text.lines().next().unwrap_or("");
        let sep = [';', '\t', ','].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(';');
        let mut rows = split_rows(text, sep).into_iter();
        let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|t| t.trim().to_lowercase()).collect();
        let col = |names: &[&str]| head.iter().position(|t| names.iter().any(|n| t.starts_with(n)));
        let (Some(q), Some(a)) =
            (col(&["qu", "qt", "nombre", "count", "anzahl", "menge", "stück"]), col(&["ref", "réf", "art"]))
        else {
            return Err(lang::tr!(
                "il faut une colonne « Quantité » et une colonne « Référence »",
                "it needs a “Quantity” column and an “Article” column",
                "es braucht eine Spalte „Anzahl“ und eine Spalte „Artikelnummer“"
            )
            .into());
        };
        let (id, system, description) = (col(&["ident", "id", "kennung"]), col(&["sys"]), col(&["dés", "des", "bez"]));
        let (mut read, mut unknown) = (0, Vec::new());
        for row in rows {
            let at = |c: Option<usize>| c.and_then(|c| row.get(c)).map_or("", |s| s.trim());
            let article = at(Some(a)).to_owned();
            let Ok(count) = at(Some(q)).parse::<usize>() else {
                if !article.is_empty() {
                    unknown.push(article);
                }
                continue;
            };
            let (key, o) = if at(id).is_empty() {
                let Some(def) = (!article.is_empty()).then(|| find(&article)).flatten() else {
                    unknown.push(article);
                    continue;
                };
                (def.id.clone(), owned(&def))
            } else {
                let (system, description) = (at(system).to_owned(), at(description).to_owned());
                (at(id).to_owned(), Owned { count: 0, system, article, description })
            };
            if count == 0 {
                self.items.remove(&key);
            } else {
                self.items.insert(key, Owned { count: count.min(9999), ..o });
            }
            read += 1;
        }
        Ok((read, unknown))
    }
}

fn owned(def: &PartDef) -> Owned {
    Owned { count: 0, system: def.system.clone(), article: def.article.clone(), description: def.description.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::PartKind;

    fn line(system: &str, article: &str, count: usize, length: f64) -> BomLine {
        BomLine {
            def: if article.is_empty() { system.into() } else { format!("{system}/{article}") },
            system: system.into(),
            article: article.into(),
            scale: "HO".into(),
            description: "Straight; \"long\"".into(),
            kind: PartKind::Straight,
            count,
            length,
        }
    }

    #[test]
    fn only_what_is_missing_is_bought() {
        let (a, flex) = (line("Trix C-Track", "62188", 6, 0.0), line(crate::FLEX_SYSTEM, "", 3, 1950.0));
        let hand = line(crate::handlaid::HANDLAID_SYSTEM, "x", 2, 0.0);
        let mut s = Shelf::default();
        s.set(&a, 4);
        s.set(&flex, 1);
        assert_eq!((s.missing(&a), s.missing(&flex), s.missing(&hand)), (2, 2, 0));
        let n_flex = BomLine { scale: "N".into(), ..flex.clone() };
        assert_eq!(s.missing(&n_flex), 3, "flexible track of another scale does not help");
        s.set(&a, 10);
        assert_eq!(s.missing(&a), 0, "too many is no problem");
        assert_eq!(s.receive(&[a.clone(), flex.clone(), hand]), 2);
        assert_eq!((s.count(&a), s.count(&flex)), (10, 3));
        s.set(&a, 0);
        assert_eq!(s.items.len(), 1);
    }

    #[test]
    fn csv_there_and_back_and_from_a_plain_list() {
        let mut s = Shelf::default();
        s.set(&line("Trix C-Track", "62188", 0, 0.0), 12);
        s.set(&line(crate::FLEX_SYSTEM, "", 0, 0.0), 2);
        let mut back = Shelf::default();
        for _ in 0..2 {
            assert_eq!(back.import_csv(&s.to_csv(), |_| None).unwrap(), (2, vec![]));
        }
        assert_eq!(back, s, "read twice, counted once");
        let (n, unknown) = back.import_csv("Référence,Quantité\n99999,3\n,\n", |_| None).unwrap();
        assert_eq!((n, unknown), (0, vec!["99999".to_owned()]));
        assert!(back.import_csv("a,b\n1,2", |_| None).is_err());
    }
}
