//! Buildings and other scenery of the XTrackCAD libraries (`STRUCTURE` records), reduced to
//! what a plan needs: a name and the room they take on the table.

use crate::xtp::{tokenize, xtc_angle_to_rad};
use crate::{MM_PER_INCH, decode};
use geom::{Bounds, Vec2};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Building {
    pub maker: String,
    pub name: String,
    pub article: String,
    pub scale: String,
    /// Width and depth (mm).
    pub size: Vec2,
    /// Its drawing, line by line.
    pub body: Vec<Vec<String>>,
}

impl Building {
    /// As written in the library: maker, name and article separated by tabs.
    pub fn title(&self) -> String {
        format!("{}\t{}\t{}", self.maker, self.name, self.article)
    }

    /// Lower-case text searched by the user.
    pub fn search_text(&self) -> String {
        format!("{} {} {}", self.maker, self.name, self.article).to_lowercase()
    }
}

/// `maker<TAB>name<TAB>article`.
pub fn split_title(title: &str) -> [String; 3] {
    let mut f = title.split('\t').map(|s| s.trim().to_owned());
    [(); 3].map(|()| f.next().unwrap_or_default())
}

/// Room taken by the drawing of a structure, in its own frame (mm).
pub fn footprint(body: &[Vec<String>]) -> Option<Bounds> {
    let mut pts: Vec<Vec2> = Vec::new();
    for t in body {
        let n = |i: usize| t.get(i).and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite());
        let at = |i: usize| Some(Vec2::new(n(i)?, n(i + 1)?));
        let Some(kind) = t.first() else { continue };
        // the points of a polygon, one per line
        if kind.parse::<f64>().is_ok() {
            pts.extend(at(0));
            continue;
        }
        // newer records ("L3") carry a height after each point
        let tall = usize::from(kind.ends_with(['3', '4']));
        match kind.chars().next() {
            Some('L' | 'S' | 'Q' | 'B') => {
                if let (Some(a), Some(b)) = (at(3), at(5 + tall)) {
                    pts.extend([a, b]);
                }
            }
            Some('G') => {
                if let (Some(r), Some(c)) = (n(3), at(4)) {
                    pts.extend([c - Vec2::new(r, r), c + Vec2::new(r, r)]);
                }
            }
            Some('A' | 'C') => {
                if let (Some(r), Some(c), Some(a), Some(sweep)) = (n(3), at(4), n(6 + tall), n(7 + tall)) {
                    let arc =
                        (0..=12).map(|k| c + Vec2::from_angle(xtc_angle_to_rad(a + sweep * k as f64 / 12.0)) * r.abs());
                    pts.extend(arc);
                }
            }
            _ => {}
        }
    }
    let first = *pts.first()?;
    let (lo, hi) = pts.iter().fold((first, first), |(lo, hi), p| {
        (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)))
    });
    let b = Bounds { min: lo * MM_PER_INCH, max: hi * MM_PER_INCH };
    (b.size().x > 1.0 && b.size().y > 1.0).then_some(b)
}

/// The structures of a library file.
pub fn parse(text: &str) -> Vec<Building> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if !line.starts_with("STRUCTURE ") {
            continue;
        }
        let header = tokenize(line);
        let mut body = Vec::new();
        while let Some(l) = lines.next_if(|l| l.starts_with([' ', '\t'])) {
            if l.trim_start().starts_with("END") {
                break;
            }
            body.push(tokenize(l.trim()));
        }
        if let (Some(scale), Some(title), Some(b)) = (header.get(1), header.get(2), footprint(&body)) {
            let [maker, name, article] = split_title(title);
            if !name.is_empty() {
                out.push(Building { maker, name, article, scale: scale.clone(), size: b.size(), body });
            }
        }
    }
    out
}

/// The structures of every library file of a directory, by maker then name.
pub fn load_dir(dir: &Path) -> Vec<Building> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<Building> = files
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xtp")))
        .filter_map(|p| std::fs::read(p).ok())
        .flat_map(|b| parse(&decode(&b)))
        .collect();
    out.sort_by_cached_key(|b| (b.maker.to_lowercase(), b.name.to_lowercase(), b.article.clone()));
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_polygon_gives_the_footprint() {
        let v = parse(
            "STRUCTURE HO \"Faller\tGare\t110\"\n\tF3 0 0.000000 4\n\t\t0 0 0\n\t\t4 0 0\n\t\t4 2 0\n\t\t0 2 0\n\tEND\n",
        );
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].maker.as_str(), v[0].name.as_str(), v[0].article.as_str()), ("Faller", "Gare", "110"));
        assert!(v[0].size.distance(Vec2::new(101.6, 50.8)) < 1e-6);
    }

    #[test]
    fn the_libraries_hold_many_buildings() {
        let v = load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/params"));
        assert!(v.len() > 1000, "{}", v.len());
        assert!(v.iter().filter(|b| b.scale == "HO").count() > 100);
        assert!(v.iter().all(|b| b.size.x < 20_000.0 && b.size.y < 20_000.0));
    }
}
