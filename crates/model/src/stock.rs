//! The user's rolling stock: locomotives, coaches and wagons, kept across
//! layouts, from which trains are made up. Exchanged as CSV (semicolon
//! separated, decimal comma, as spreadsheets expect in French).

use crate::sim::{Vehicle, VehicleKind};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StockItem {
    pub id: u32,
    pub kind: VehicleKind,
    pub name: String,
    pub maker: String,
    /// Manufacturer's article number.
    pub article: String,
    /// Length over buffers (mm).
    pub length: f64,
    pub color: [u8; 3],
    pub notes: String,
    /// Price paid (€).
    pub price: Option<f64>,
    /// Date bought, as the user writes it.
    pub date: String,
}

impl Default for StockItem {
    fn default() -> Self {
        StockItem::new(VehicleKind::Loco)
    }
}

impl StockItem {
    /// A new item with sensible H0 defaults for its kind.
    pub fn new(kind: VehicleKind) -> StockItem {
        let (name, length, color) = match kind {
            VehicleKind::Loco => {
                (lang::tr!("Nouvelle locomotive", "New locomotive", "Neue Lokomotive"), 190.0, [200, 40, 40])
            }
            VehicleKind::Coach => {
                (lang::tr!("Nouvelle voiture", "New coach", "Neuer Personenwagen"), 260.0, [22, 120, 70])
            }
            VehicleKind::Wagon => (lang::tr!("Nouveau wagon", "New wagon", "Neuer Güterwagen"), 120.0, [130, 80, 50]),
        };
        StockItem {
            id: 0,
            kind,
            name: name.into(),
            maker: String::new(),
            article: String::new(),
            length,
            color,
            notes: String::new(),
            price: None,
            date: String::new(),
        }
    }

    /// The vehicle this item puts in a train.
    pub fn vehicle(&self) -> Vehicle {
        Vehicle {
            kind: self.kind,
            name: self.name.clone(),
            length: self.length.max(10.0),
            color: Some(self.color),
            turned: false,
        }
    }

    fn matches(&self, words: &[String]) -> bool {
        let hay = fold(&format!(
            "{} {} {} {} {} {}",
            self.kind.label(),
            self.name,
            self.maker,
            self.article,
            self.notes,
            self.date
        ));
        words.iter().all(|w| hay.contains(w.as_str()))
    }
}

/// Lower case without accents, for searching.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Kind,
    Name,
    Maker,
    Article,
    Length,
    Price,
    Date,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Inventory {
    pub items: Vec<StockItem>,
}

impl Inventory {
    fn next_id(&self) -> u32 {
        self.items.iter().map(|i| i.id).max().unwrap_or(0) + 1
    }

    /// Add an item; returns the id given to it.
    pub fn add(&mut self, mut item: StockItem) -> u32 {
        item.id = self.next_id();
        self.items.push(item);
        self.items.last().unwrap().id
    }

    pub fn get(&self, id: u32) -> Option<&StockItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut StockItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    /// A copy of an item, just after it. Returns the copy's id.
    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let pos = self.items.iter().position(|i| i.id == id)?;
        let mut copy = self.items[pos].clone();
        copy.id = self.next_id();
        copy.name += lang::tr!(" (copie)", " (copy)", " (Kopie)");
        let new = copy.id;
        self.items.insert(pos + 1, copy);
        Some(new)
    }

    pub fn remove(&mut self, id: u32) {
        self.items.retain(|i| i.id != id);
    }

    /// Ids of the items matching every word of `query`, in the given order.
    pub fn list(&self, query: &str, key: SortKey, ascending: bool) -> Vec<u32> {
        let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
        let mut v: Vec<&StockItem> = self.items.iter().filter(|i| i.matches(&words)).collect();
        let text = |a: &str, b: &str| fold(a).cmp(&fold(b));
        v.sort_by(|a, b| {
            let o = match key {
                SortKey::Kind => a.kind.cmp(&b.kind),
                SortKey::Name => Ordering::Equal,
                SortKey::Maker => text(&a.maker, &b.maker),
                SortKey::Article => text(&a.article, &b.article),
                SortKey::Length => a.length.total_cmp(&b.length),
                SortKey::Price => a.price.unwrap_or(-1.0).total_cmp(&b.price.unwrap_or(-1.0)),
                SortKey::Date => text(&a.date, &b.date),
            };
            let o = if ascending { o } else { o.reverse() };
            o.then_with(|| text(&a.name, &b.name))
        });
        v.into_iter().map(|i| i.id).collect()
    }

    // ---------- CSV ----------

    /// The inventory as CSV, with a header line.
    pub fn to_csv(&self) -> String {
        let mut out = String::from("\u{feff}");
        out += &header().join(";");
        out += "\r\n";
        for i in &self.items {
            let num = |v: f64| {
                let s = format!("{v:.2}");
                let s = s.trim_end_matches('0').trim_end_matches('.');
                s.replace('.', lang::point())
            };
            let fields = [
                i.kind.label().to_owned(),
                i.name.clone(),
                i.maker.clone(),
                i.article.clone(),
                num(i.length),
                format!("#{:02x}{:02x}{:02x}", i.color[0], i.color[1], i.color[2]),
                i.notes.clone(),
                i.price.map(num).unwrap_or_default(),
                i.date.clone(),
            ];
            out += &fields.iter().map(|f| quote(f)).collect::<Vec<_>>().join(";");
            out += "\r\n";
        }
        out
    }

    /// Add the items of a CSV file (ours, or a spreadsheet's with recognisable
    /// column titles). Returns how many were added.
    pub fn import_csv(&mut self, text: &str) -> Result<usize, String> {
        let items = parse_csv(text)?;
        let n = items.len();
        for i in items {
            self.add(i);
        }
        Ok(n)
    }
}

fn header() -> [&'static str; 9] {
    lang::tr!(
        ["Type", "Nom", "Fabricant", "Référence", "Longueur (mm)", "Couleur", "Notes", "Prix (€)", "Date"],
        ["Kind", "Name", "Maker", "Article", "Length (mm)", "Colour", "Notes", "Price (€)", "Date"],
        ["Typ", "Name", "Hersteller", "Artikelnummer", "Länge (mm)", "Farbe", "Notizen", "Preis (€)", "Datum"]
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Kind,
    Name,
    Maker,
    Article,
    Length,
    Color,
    Notes,
    Price,
    Date,
}

const ORDER: [Col; 9] =
    [Col::Kind, Col::Name, Col::Maker, Col::Article, Col::Length, Col::Color, Col::Notes, Col::Price, Col::Date];

fn column(title: &str) -> Option<Col> {
    let t = fold(title.trim());
    let starts = |p: &[&str]| p.iter().any(|p| t.starts_with(p));
    Some(if starts(&["type", "kind", "genre", "categ", "typ"]) {
        Col::Kind
    } else if starts(&["nom", "name", "design", "modele", "bezeich"]) {
        Col::Name
    } else if starts(&["fab", "manuf", "marque", "brand", "maker", "herst", "marke"]) {
        Col::Maker
    } else if starts(&["ref", "art", "num", "item", "bestell"]) {
        Col::Article
    } else if starts(&["long", "len", "lup", "lhp", "taille", "lang"]) {
        Col::Length
    } else if starts(&["coul", "col", "farb"]) {
        Col::Color
    } else if starts(&["note", "comment", "remarque", "notiz", "bemerk"]) {
        Col::Notes
    } else if starts(&["prix", "price", "cout", "cost", "preis"]) {
        Col::Price
    } else if starts(&["date", "achat", "bought", "datum", "kauf"]) {
        Col::Date
    } else {
        return None;
    })
}

pub(crate) fn quote(f: &str) -> String {
    if f.contains([';', ',', '"', '\n', '\r']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.to_owned() }
}

/// Split CSV text into rows of fields, with `sep` as separator.
pub(crate) fn split_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

fn number(s: &str) -> Option<f64> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}' && *c != '€')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let t = t.trim_end_matches("mm");
    if t.is_empty() { None } else { t.parse().ok() }
}

fn kind(s: &str) -> VehicleKind {
    let t = fold(s.trim());
    let starts = |p: &[&str]| p.iter().any(|p| t.starts_with(p));
    if starts(&["loc", "auto", "motri", "lok", "trieb"]) {
        VehicleKind::Loco
    } else if starts(&["voit", "coach", "pass", "car", "person", "reise"]) {
        VehicleKind::Coach
    } else {
        VehicleKind::Wagon
    }
}

fn color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// Items of a CSV text. The separator (`;`, `,` or tab) is the one of the first line.
pub fn parse_csv(text: &str) -> Result<Vec<StockItem>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let sep = [';', '\t', ',']
        .into_iter()
        .max_by_key(|&c| (first.matches(c).count(), c == ';'))
        .filter(|&c| first.contains(c))
        .unwrap_or(';');
    let mut rows = split_rows(text, sep).into_iter();
    let Some(head) = rows.next() else { return Ok(Vec::new()) };
    let titled: Vec<Option<Col>> = head.iter().map(|h| column(h)).collect();
    let has_header = titled.iter().filter(|c| c.is_some()).count() >= 2;
    let cols: Vec<Option<Col>> = if has_header { titled } else { ORDER.iter().map(|&c| Some(c)).collect() };
    if !cols.contains(&Some(Col::Name)) {
        return Err(lang::tr!("colonne « Nom » introuvable", "no “Name” column", "keine Spalte „Name“").into());
    }
    let data: Vec<Vec<String>> = if has_header { rows.collect() } else { std::iter::once(head).chain(rows).collect() };
    let mut out = Vec::new();
    for (line, row) in data.into_iter().enumerate() {
        let get = |c: Col| cols.iter().position(|&x| x == Some(c)).and_then(|i| row.get(i)).map(|s| s.trim());
        let k = get(Col::Kind).map_or(VehicleKind::Wagon, kind);
        let mut item = StockItem::new(k);
        item.name = get(Col::Name).unwrap_or_default().to_owned();
        if item.name.is_empty() {
            continue;
        }
        item.maker = get(Col::Maker).unwrap_or_default().to_owned();
        item.article = get(Col::Article).unwrap_or_default().to_owned();
        if let Some(l) = get(Col::Length).filter(|s| !s.is_empty()) {
            item.length = number(l).filter(|v| *v > 0.0).ok_or_else(|| {
                lang::trf!(
                    "ligne {} : longueur « {l} » illisible",
                    "line {}: length “{l}” cannot be read",
                    "Zeile {0}: Länge „{l}“ ist nicht lesbar",
                    line + 1 + has_header as usize
                )
            })?;
        }
        if let Some(c) = get(Col::Color).and_then(color) {
            item.color = c;
        }
        item.notes = get(Col::Notes).unwrap_or_default().to_owned();
        item.price = get(Col::Price).and_then(number);
        item.date = get(Col::Date).unwrap_or_default().to_owned();
        out.push(item);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inv = Inventory::default();
        let mut br = StockItem::new(VehicleKind::Loco);
        br.name = "BR 218".into();
        br.maker = "Trix".into();
        br.article = "22841".into();
        br.length = 189.5;
        br.price = Some(249.9);
        br.notes = "son; \"digital\"".into();
        inv.add(br);
        let mut c = StockItem::new(VehicleKind::Coach);
        c.name = "Voiture Bm".into();
        c.maker = "Roco".into();
        c.length = 282.0;
        inv.add(c);
        let mut w = StockItem::new(VehicleKind::Wagon);
        w.name = "Wagon à bâche".into();
        w.maker = "Märklin".into();
        w.length = 115.0;
        w.date = "2024-12-24".into();
        inv.add(w);
        inv
    }

    #[test]
    fn search_ignores_case_and_accents_and_sorts() {
        let inv = sample();
        assert_eq!(inv.list("marklin", SortKey::Name, true), vec![3]);
        assert_eq!(inv.list("WAGON bache", SortKey::Name, true), vec![3]);
        assert_eq!(inv.list("", SortKey::Kind, true), vec![1, 2, 3]);
        assert_eq!(inv.list("", SortKey::Length, false), vec![2, 1, 3]);
        assert_eq!(inv.list("", SortKey::Price, false)[0], 1);
        assert_eq!(inv.list("voiture", SortKey::Name, true), vec![2]);
    }

    #[test]
    fn duplicate_and_remove() {
        let mut inv = sample();
        let d = inv.duplicate(1).unwrap();
        assert_eq!(inv.items[1].id, d);
        assert_eq!(inv.get(d).unwrap().name, "BR 218 (copie)");
        assert_eq!(inv.get(d).unwrap().article, "22841");
        inv.remove(1);
        assert!(inv.get(1).is_none());
        assert_eq!(inv.items.len(), 3);
        assert_ne!(inv.add(StockItem::default()), d, "ids are not reused while the copy exists");
    }

    #[test]
    fn csv_round_trip() {
        let inv = sample();
        let csv = inv.to_csv();
        assert!(csv.contains("189,5"), "decimal comma: {csv}");
        assert!(csv.contains("\"son; \"\"digital\"\"\""));
        let mut back = Inventory::default();
        assert_eq!(back.import_csv(&csv), Ok(3));
        assert_eq!(back, inv);
    }

    #[test]
    fn csv_from_a_spreadsheet() {
        let text =
            "Name,Manufacturer,Length,Type,Price\nV 200,Trix,\"210,0\",Locomotive,199\nTank wagon,Roco,98.5,wagon,\n\n";
        let items = parse_csv(text).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "V 200");
        assert_eq!(items[0].kind, VehicleKind::Loco);
        assert_eq!(items[0].length, 210.0);
        assert_eq!(items[0].price, Some(199.0));
        assert_eq!(items[1].kind, VehicleKind::Wagon);
        assert_eq!(items[1].length, 98.5);
        assert_eq!(items[1].price, None);
        assert!(parse_csv("Nom;Longueur\nX;beaucoup").unwrap_err().contains("ligne 2"));
        // no header: our column order
        let items = parse_csv("Voiture;Couchettes;Fleischmann;5099;265").unwrap();
        assert_eq!((items[0].kind, items[0].length), (VehicleKind::Coach, 265.0));
    }

    #[test]
    fn items_make_vehicles() {
        let inv = sample();
        let v = inv.get(1).unwrap().vehicle();
        assert_eq!((v.kind, v.length, v.name.as_str()), (VehicleKind::Loco, 189.5, "BR 218"));
        assert_eq!(v.color, Some([200, 40, 40]));
    }

    #[test]
    fn a_colour_in_words_is_not_a_colour_code() {
        // six bytes, but not six characters
        for s in ["béton", "éàü", "+1+2+3", "#12345", ""] {
            assert_eq!(color(s), None, "{s}");
        }
        assert_eq!(color(" #0A64ff "), Some([10, 100, 255]));
    }

    #[test]
    fn a_german_list_is_read_back() {
        lang::set(lang::Lang::De);
        let mut inv = Inventory::default();
        for (k, name) in VehicleKind::ALL.into_iter().zip(["BR 218", "Bnrz", "Kesselwagen"]) {
            let mut i = StockItem::new(k);
            (i.name, i.maker, i.article, i.notes) = (name.into(), "Trix".into(), "22841".into(), "gewartet".into());
            i.price = Some(229.5);
            inv.add(i);
        }
        let mut back = Inventory::default();
        assert_eq!(back.import_csv(&inv.to_csv()), Ok(3));
        let what = |v: &Inventory| -> Vec<_> {
            let one = |i: &StockItem| (i.kind, i.name.clone(), i.maker.clone(), i.article.clone(), i.price, i.length);
            v.items.iter().map(one).collect()
        };
        assert_eq!(what(&back), what(&inv));
        assert_eq!(back.items[0].notes, "gewartet");
    }
}
