//! Wiring diagrams of the layout's own circuits, turnouts and signals, in their
//! present state. Drawn by the app, or written as SVG to print.
//!
//! After the Märklin 74491 leaflet (one yellow common wire at 16 V, a blue wire
//! per coil through the control box, limit switches), the Viessmann 4011 leaflet
//! (LED signals: common positive wire with its diode, one resistor per LED) and
//! the Roco 10767 manual (reversing loops).

use crate::dcc::Packet;
use crate::network::Network;
use crate::power::{Power, System, Wiring, ZoneId};
use crate::sim::{Aspect, Sim};
use crate::{Layout, PartId};
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// Rail on the right, positive when driving forwards; DCC wire J.
    Red,
    /// The other rail; DCC wire K. Also the control wires of turnouts.
    Blue,
    /// 16 V supply of accessories, and their return.
    Yellow,
    Brown,
    Green,
    Rail,
    Grey,
}

impl Ink {
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Ink::Red => [0xD9, 0x2D, 0x20],
            Ink::Blue => [0x2B, 0x6C, 0xD9],
            Ink::Yellow => [0xE0, 0xA8, 0x00],
            Ink::Brown => [0x8A, 0x55, 0x2C],
            Ink::Green => [0x16, 0xA3, 0x4A],
            Ink::Rail => [0x8A, 0x90, 0x98],
            Ink::Grey => [0x8A, 0x90, 0x98],
        }
    }
}

/// What a button of a diagram does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Throw(PartId, usize),
    /// Hold a signal at stop, or give it back.
    Signal(usize),
}

type P = (f32, f32);

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A wire; `live` when current can flow in it now.
    Wire {
        pts: Vec<P>,
        ink: Ink,
        live: bool,
        width: f32,
    },
    Case {
        at: P,
        size: P,
        title: String,
        lines: Vec<String>,
    },
    Lamp {
        at: P,
        ink: Ink,
        lit: bool,
    },
    Resistor {
        at: P,
    },
    Diode {
        at: P,
    },
    /// A contact on a horizontal wire, `from` to `to`.
    Contact {
        from: P,
        to: P,
        closed: bool,
    },
    Coil {
        at: P,
        size: P,
        live: bool,
    },
    Dot {
        at: P,
        ink: Ink,
    },
    /// `anchor`: 0 left, 0.5 centred, 1 right.
    Text {
        at: P,
        size: f32,
        anchor: f32,
        text: String,
    },
    Button {
        at: P,
        size: P,
        label: String,
        on: bool,
        action: Action,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diagram {
    pub title: String,
    pub size: P,
    pub items: Vec<Item>,
    pub notes: Vec<String>,
}

impl Diagram {
    fn wire(&mut self, ink: Ink, live: bool, pts: &[P]) {
        self.items.push(Item::Wire { pts: pts.to_vec(), ink, live, width: 2.0 });
    }
    fn rail(&mut self, a: P, b: P) {
        self.items.push(Item::Wire { pts: vec![a, b], ink: Ink::Rail, live: false, width: 5.0 });
    }
    fn case(&mut self, at: P, size: P, title: &str, lines: &[String]) {
        self.items.push(Item::Case { at, size, title: title.into(), lines: lines.to_vec() });
    }
    fn text(&mut self, at: P, size: f32, anchor: f32, text: impl Into<String>) {
        self.items.push(Item::Text { at, size, anchor, text: text.into() });
    }
    fn dot(&mut self, at: P, ink: Ink) {
        self.items.push(Item::Dot { at, ink });
    }
}

fn volts(v: f64) -> String {
    format!("{v:+.1} V").replace('.', lang::point())
}

/// Supply of the track, circuit by circuit.
pub fn supply(layout: &Layout, w: &Wiring, power: &Power, sim: &Sim) -> Diagram {
    const ROW: f32 = 96.0;
    let dcc = layout.power.system == System::Dcc;
    let n = w.zones.len().max(1) as f32;
    let height = 40.0 + n * ROW;
    let mut d = Diagram {
        title: lang::tr!("Alimentation de la voie", "Track power supply", "Stromversorgung der Gleise").into(),
        size: (800.0, height),
        ..Default::default()
    };
    let on = |z: ZoneId| !power.tripped.contains(&z) && if dcc { power.on } else { power.volts_of(z).abs() > 0.1 };
    if dcc {
        let state = if power.on {
            lang::tr!("sous tension", "on", "ein")
        } else {
            lang::tr!("courant coupé", "power cut", "Strom aus")
        };
        d.case(
            (10.0, 30.0),
            (150.0, height - 60.0),
            lang::tr!("Centrale DCC", "DCC command station", "DCC-Zentrale"),
            &[lang::tr!("et son booster", "and its booster", "und ihr Booster").into(), state.into()],
        );
        let end = 30.0 + (n - 1.0) * ROW + 62.0;
        d.wire(Ink::Red, power.on, &[(160.0, 46.0), (190.0, 46.0), (190.0, end - 26.0)]);
        d.wire(Ink::Blue, power.on, &[(160.0, 72.0), (210.0, 72.0), (210.0, end)]);
    } else {
        d.case(
            (10.0, 30.0),
            (150.0, height - 60.0),
            lang::tr!("Transformateur", "Transformer", "Trafo"),
            &[
                lang::tr!("230 V → basse tension", "230 V → low voltage", "230 V → Kleinspannung").into(),
                lang::tr!(
                    "un seul, ou un par régulateur",
                    "a single one, or one per throttle",
                    "ein einziger oder einer je Fahrregler"
                )
                .into(),
            ],
        );
    }
    for (i, z) in w.zones.iter().enumerate() {
        let y = 30.0 + i as f32 * ROW;
        let (top, low) = (y + 36.0, y + 62.0);
        let live = on(z.id);
        let has_module = matches!(z.id, ZoneId::Block(b) if layout.power.reversers.contains(&b));
        let (title, lines) = if dcc {
            if has_module {
                (
                    lang::tr!("Module de boucle", "Loop module", "Kehrschleifenmodul"),
                    vec![
                        lang::tr!("inverse la polarité seul", "reverses polarity by itself", "polt von selbst um")
                            .to_owned(),
                    ],
                )
            } else {
                (
                    lang::tr!("Détecteur", "Detector", "Melder"),
                    vec![
                        lang::tr!(
                            "d'occupation (facultatif)",
                            "of occupation (optional)",
                            "für Besetztmeldung (freiwillig)"
                        )
                        .to_owned(),
                    ],
                )
            }
        } else {
            let v = power.volts_of(z.id);
            let way = if v.abs() < 0.1 {
                lang::tr!("arrêt", "stop", "Halt")
            } else if v > 0.0 {
                lang::tr!("sens +", "forward", "vorwärts")
            } else {
                lang::tr!("sens −", "reverse", "rückwärts")
            };
            (lang::tr!("Régulateur", "Throttle", "Fahrregler"), vec![format!("{} · {way}", volts(v))])
        };
        d.case((250.0, y + 14.0), (150.0, 62.0), title, &lines);
        if dcc {
            d.dot((190.0, top), Ink::Red);
            d.dot((210.0, low), Ink::Blue);
            d.wire(Ink::Red, power.on, &[(190.0, top), (250.0, top)]);
            d.wire(Ink::Blue, power.on, &[(210.0, low), (250.0, low)]);
        } else {
            d.wire(Ink::Grey, false, &[(160.0, y + 45.0), (250.0, y + 45.0)]);
        }
        d.rail((500.0, top), (780.0, top));
        d.rail((500.0, low), (780.0, low));
        d.wire(Ink::Red, live, &[(400.0, top), (560.0, top)]);
        d.wire(Ink::Blue, live, &[(400.0, low), (560.0, low)]);
        d.dot((560.0, top), Ink::Red);
        d.dot((560.0, low), Ink::Blue);
        let state = if power.tripped.contains(&z.id) {
            lang::tr!(" · COURT-CIRCUIT", " · SHORT CIRCUIT", " · KURZSCHLUSS").to_owned()
        } else {
            let on: Vec<&str> = sim
                .trains
                .iter()
                .filter(|t| t.parts().any(|p| z.parts.contains(&p)))
                .map(|t| t.name.as_str())
                .collect();
            if on.is_empty() { String::new() } else { format!(" · {}", on.join(", ")) }
        };
        d.text((500.0, y + 14.0), 13.0, 0.0, format!("{}{state}", z.name));
        d.text(
            (500.0, y + 80.0),
            11.0,
            0.0,
            lang::trf!(
                "{:.1} m · {} raccordement{}",
                "{:.1} m · {} feed{}",
                "{0:.1} m · {1} [[Einspeisung|Einspeisungen]]{2:.0}",
                z.length / 1000.0,
                z.feeds.len(),
                if z.feeds.len() > 1 { "s" } else { "" }
            )
            .replace('.', lang::point()),
        );
    }
    if !w.cuts.is_empty() {
        d.notes.push(lang::trf!(
            "Entre deux circuits, isolez les deux rails. Joints à préparer : {}, marqués d'un double trait sur le plan.", "Between two circuits, insulate both rails. Joints to prepare: {}, marked by a double line on \
the plan.", "Zwischen zwei Stromkreisen beide Schienen trennen. Vorzubereitende Trennstellen: {0}, auf \
             dem Plan mit doppeltem Strich markiert.",
            w.cuts.len()
        ));
    }
    d.notes.push(
        lang::tr!(
            "Un raccordement tous les 2 m environ garde une tension régulière.",
            "A feed every 2 m or so keeps the voltage even.",
            "Etwa alle 2 m eine Einspeisung hält die Spannung gleichmäßig."
        )
        .into(),
    );
    if dcc {
        d.notes.push(
            lang::tr!(
                "La voie porte en permanence le courant et les ordres ; chaque décodeur ne suit que son adresse.",
                "The track always carries both power and commands; each decoder only follows its own address.",
                "Das Gleis führt ständig Strom und Befehle; jeder Decoder folgt nur seiner eigenen Adresse."
            )
            .into(),
        );
    } else {
        d.notes.push(
            lang::tr!("Le rail de droite dans le sens de la marche est positif : inverser la tension inverse tous les trains du circuit.", "The right-hand rail in the direction of travel is positive: reversing the voltage reverses \
every train on the circuit.", "Die in Fahrtrichtung rechte Schiene ist positiv: Umpolen der Spannung kehrt alle Züge des \
             Stromkreises um.")
                .into(),
        );
    }
    d
}

/// Motor of a turnout. `pulse`: it has just been thrown, current runs through its coil.
pub fn turnout(layout: &Layout, net: &Network, sim: &Sim, part: PartId, name: &str, pulse: bool) -> Diagram {
    let positions = net.nodes.get(&part).map_or(2, |n| n.positions.max(2));
    let pos = sim.position(part);
    let dcc = layout.power.system == System::Dcc;
    let rows = positions as f32;
    let height = 120.0 + rows * 50.0;
    let mut d = Diagram { title: name.to_owned(), size: (760.0, height), ..Default::default() };
    let label = |k: usize| match (k, positions) {
        (0, _) => lang::tr!("Direct", "Straight", "Gerade").to_owned(),
        (_, 2) => lang::tr!("Dévié", "Diverging", "Abzweig").to_owned(),
        _ => lang::trf!("Dévié {k}", "Diverging {k}", "Abzweig {k}"),
    };
    let row = |k: usize| 76.0 + k as f32 * 50.0;
    d.case(
        (560.0, 20.0),
        (190.0, height - 40.0),
        lang::tr!("Moteur d'aiguillage", "Turnout motor", "Weichenantrieb"),
        &[],
    );
    let coil = |d: &mut Diagram, k: usize| {
        d.items.push(Item::Coil { at: (600.0, row(k) - 9.0), size: (70.0, 18.0), live: pulse && k == pos });
        d.text((710.0, row(k)), 11.0, 0.5, label(k));
    };
    if dcc {
        let motor = layout.control.motor(part);
        let on = motor.is_some();
        let address = motor.map_or(lang::tr!("sans adresse", "no address", "keine Adresse").to_owned(), |m| {
            lang::trf!("adresse {}", "address {}", "Adresse {0}", m.address)
        });
        d.case(
            (10.0, 20.0),
            (170.0, height - 40.0),
            lang::tr!("Centrale DCC", "DCC command station", "DCC-Zentrale"),
            &[],
        );
        d.wire(Ink::Red, on, &[(180.0, 60.0), (270.0, 60.0)]);
        d.wire(Ink::Blue, on, &[(180.0, 84.0), (270.0, 84.0)]);
        d.case(
            (270.0, 20.0),
            (170.0, height - 40.0),
            lang::tr!("Décodeur d'accessoires", "Accessory decoder", "Zubehördecoder"),
            &[address],
        );
        for k in 0..positions {
            d.items.push(Item::Button {
                at: (25.0, row(k) + 14.0),
                size: (140.0, 26.0),
                label: label(k),
                on: k == pos,
                action: Action::Throw(part, k),
            });
            d.wire(Ink::Blue, pulse && k == pos, &[(440.0, row(k)), (600.0, row(k))]);
            coil(&mut d, k);
        }
        if let Some(m) = motor {
            d.notes.push(match Packet::accessory(m.address, pos == 0) {
                Some(p) => lang::trf!(
                    "Dernier ordre pour cette position : {} (dernier octet : contrôle).",
                    "Last command for this position: {} (last byte: check).",
                    "Letzter Befehl für diese Stellung: {0} (letztes Byte: Prüfung).",
                    p.binary()
                ),
                None => lang::trf!(
                    "L'adresse {} n'existe pas en DCC : donnez-en une de 1 à {}. Aucun ordre n'est envoyé.",
                    "Address {} does not exist in DCC: give one from 1 to {}. No command is sent.",
                    "Die Adresse {0} gibt es bei DCC nicht: Vergeben Sie eine von 1 bis {1}. Es wird kein Befehl \
                     gesendet.",
                    m.address,
                    crate::dcc::MAX_ACCESSORY
                ),
            });
        }
        d.notes.push(
            lang::tr!(
                "Le décodeur se branche sur la voie ou sur le bus de la centrale : aucun fil jusqu'au pupitre.",
                "The decoder connects to the track or to the command station's bus: no wire to the control \
panel.",
                "Der Decoder wird an das Gleis oder an den Bus der Zentrale angeschlossen: kein Kabel zum \
                 Stellpult."
            )
            .into(),
        );
    } else {
        d.case(
            (10.0, 20.0),
            (130.0, height - 40.0),
            lang::tr!("Alimentation", "Supply", "Versorgung"),
            &[lang::tr!("16 V accessoires", "16 V accessories", "16 V Zubehör").into()],
        );
        d.text((132.0, 60.0), 11.0, 1.0, "L");
        d.text((132.0, height - 30.0), 11.0, 1.0, "0");
        d.case((250.0, 54.0), (180.0, height - 104.0), "", &[]);
        d.text(
            (340.0, 70.0 - 26.0),
            13.0,
            0.5,
            lang::tr!("Pupitre (poussoirs)", "Control panel (push buttons)", "Stellpult (Taster)"),
        );
        let common = 40.0;
        d.wire(
            Ink::Yellow,
            pulse,
            &[(140.0, 60.0), (200.0, 60.0), (200.0, 20.0 - 8.0), (585.0, 12.0), (585.0, common + 10.0)],
        );
        d.wire(Ink::Yellow, pulse, &[(585.0, common + 10.0), (585.0, row(positions - 1)), (600.0, row(positions - 1))]);
        for k in 0..positions {
            let y = row(k);
            if k + 1 < positions {
                d.wire(Ink::Yellow, pulse, &[(585.0, y), (600.0, y)]);
                d.dot((585.0, y), Ink::Yellow);
            }
            coil(&mut d, k);
            // out of the coil, round to the control box
            d.wire(Ink::Blue, pulse && k == pos, &[(670.0, y), (680.0, y), (680.0, y + 17.0), (430.0, y + 17.0)]);
            d.items.push(Item::Button {
                at: (300.0, y + 4.0),
                size: (90.0, 26.0),
                label: label(k),
                on: k == pos,
                action: Action::Throw(part, k),
            });
            d.wire(Ink::Blue, pulse && k == pos, &[(390.0, y + 17.0), (430.0, y + 17.0)]);
            d.wire(Ink::Brown, pulse && k == pos, &[(300.0, y + 17.0), (225.0, y + 17.0)]);
        }
        d.wire(Ink::Brown, pulse, &[(225.0, row(0) + 17.0), (225.0, height - 30.0), (140.0, height - 30.0)]);
        d.notes.push(
            lang::tr!(
                "Fil jaune : 16 V commun. Un fil bleu par sens, relié au 0 (brun) le temps d'une pression.",
                "Yellow wire: 16 V common. One blue wire per direction, connected to 0 (brown) while the button \
is pressed.",
                "Gelbes Kabel: 16 V gemeinsam. Je Richtung ein blaues Kabel, mit 0 (braun) verbunden, \
                 solange der Taster gedrückt ist."
            )
            .into(),
        );
        d.notes.push(
            lang::tr!(
                "Le moteur a des contacts de fin de course : le courant se coupe une fois l'aiguille arrivée.",
                "The motor has limit switches: the current stops once the points have moved.",
                "Der Antrieb hat Endschalter: Der Strom wird abgeschaltet, sobald die Weiche umgelegt ist."
            )
            .into(),
        );
    }
    if positions > 2 {
        d.notes.push(
            lang::tr!(
                "Un aiguillage triple a en réalité deux moteurs, donc deux paires de commandes.",
                "A three-way turnout really has two motors, so two pairs of commands.",
                "Eine Dreiwegweiche hat in Wirklichkeit zwei Antriebe, also zwei Befehlspaare."
            )
            .into(),
        );
    }
    d
}

/// A light signal, and the stop section before it.
pub fn signal(layout: &Layout, sim: &Sim, index: usize) -> Diagram {
    let dcc = layout.power.system == System::Dcc;
    let mut d = Diagram {
        title: lang::trf!("Signal {}", "Signal {}", "Signal {0}", index + 1),
        size: (760.0, 340.0),
        ..Default::default()
    };
    let Some(s) = layout.signals.get(index) else { return d };
    let aspect = sim.aspect(s.part, s.end);
    let (feed, what) = if dcc {
        (
            lang::tr!("Décodeur de signaux", "Signal decoder", "Signaldecoder"),
            lang::tr!("branché sur la voie", "connected to the track", "am Gleis angeschlossen"),
        )
    } else {
        (
            lang::tr!("Alimentation", "Supply", "Versorgung"),
            lang::tr!("16 V accessoires", "16 V accessories", "16 V Zubehör"),
        )
    };
    d.case((10.0, 20.0), (150.0, 180.0), feed, &[what.into()]);
    d.case((560.0, 20.0), (130.0, 180.0), "Signal", &[]);
    let lamps = [(Aspect::Clear, Ink::Green), (Aspect::Caution, Ink::Yellow), (Aspect::Stop, Ink::Red)];
    // common positive wire
    d.wire(Ink::Grey, true, &[(160.0, 60.0), (660.0, 60.0), (660.0, 170.0)]);
    d.items.push(Item::Diode { at: (480.0, 60.0) });
    d.text((165.0, 50.0), 11.0, 0.0, lang::tr!("+ commun", "+ common", "+ gemeinsam"));
    for (k, (a, ink)) in lamps.into_iter().enumerate() {
        let y = 98.0 + k as f32 * 36.0;
        let lit = a == aspect;
        d.wire(ink, lit, &[(160.0, y), (240.0, y)]);
        d.items.push(Item::Contact { from: (240.0, y), to: (290.0, y), closed: lit });
        d.wire(ink, lit, &[(290.0, y), (625.0, y)]);
        d.items.push(Item::Resistor { at: (480.0, y) });
        d.wire(Ink::Grey, lit, &[(625.0, y), (660.0, y)]);
        d.dot((660.0, y), Ink::Grey);
        d.items.push(Item::Lamp { at: (625.0, y), ink, lit });
    }
    d.items.push(Item::Button {
        at: (25.0, 160.0),
        size: (120.0, 26.0),
        label: if s.closed {
            lang::tr!("Rendre automatique", "Make automatic", "Auf Automatik stellen")
        } else {
            lang::tr!("Mettre à l'arrêt", "Set to stop", "Auf Halt stellen")
        }
        .into(),
        on: s.closed,
        action: Action::Signal(index),
    });
    if layout.signal_look == crate::SignalLook::Semaphore {
        d.notes.push(
            lang::tr!(
                "Ce schéma est celui d'un signal lumineux. Le bras d'un sémaphore est mû par un moteur, à brancher selon sa notice.",
                "This diagram is for a light signal. The arm of a semaphore is moved by a motor: wire it as its instructions say.", "Dieser Schaltplan gilt für ein Lichtsignal. Der Flügel eines Formsignals wird von einem \
                 Antrieb bewegt: Schließen Sie ihn nach seiner Anleitung an."
            )
            .into(),
        );
    }
    // the track in front of it
    let stop = aspect == Aspect::Stop;
    let (top, low) = (270.0, 300.0);
    d.rail((20.0, low), (740.0, low));
    if dcc {
        d.rail((20.0, top), (740.0, top));
        d.text(
            (380.0, 240.0),
            12.0,
            0.5,
            lang::tr!("La voie reste alimentée", "The track stays powered", "Das Gleis bleibt unter Strom"),
        );
        d.notes.push(
            lang::tr!("En DCC on ne coupe pas la voie : c'est la centrale ou un ordinateur qui arrête la locomotive par un ordre.", "In DCC the track is not cut: the command station or a computer stops the locomotive with a \
command.", "Bei DCC wird das Gleis nicht abgeschaltet: Die Zentrale oder ein Computer hält die \
             Lokomotive mit einem Befehl an.")
                .into(),
        );
    } else {
        d.rail((20.0, top), (290.0, top));
        d.rail((310.0, top), (560.0, top));
        d.rail((580.0, top), (740.0, top));
        d.wire(Ink::Red, true, &[(250.0, top), (250.0, 235.0), (290.0, 235.0)]);
        d.items.push(Item::Contact { from: (290.0, 235.0), to: (340.0, 235.0), closed: !stop });
        d.wire(Ink::Red, !stop, &[(340.0, 235.0), (380.0, 235.0), (380.0, top)]);
        d.dot((250.0, top), Ink::Red);
        d.dot((380.0, top), Ink::Red);
        d.text(
            (480.0, 252.0),
            12.0,
            0.5,
            if stop {
                lang::tr!("Section d'arrêt : coupée", "Stopping section: off", "Halteabschnitt: aus")
            } else {
                lang::tr!("Section d'arrêt : alimentée", "Stopping section: on", "Halteabschnitt: ein")
            },
        );
        d.notes.push(
            lang::tr!("Un relais, commandé avec le feu rouge, coupe un rail devant le signal : la locomotive s'y arrête faute de courant.", "A relay, worked with the red light, cuts one rail before the signal: the locomotive stops \
there for lack of current.", "Ein Relais, das mit dem roten Licht schaltet, trennt eine Schiene vor dem Signal: Die \
             Lokomotive bleibt dort ohne Strom stehen.")
                .into(),
        );
    }
    d.notes.push(
        lang::tr!(
            "Une résistance par DEL, fournie avec le signal : ne branchez jamais une DEL sans elle.",
            "One resistor per LED, supplied with the signal: never connect an LED without it.",
            "Je LED ein Widerstand, der dem Signal beiliegt: Schließen Sie nie eine LED ohne ihn an."
        )
        .into(),
    );
    d
}

/// How a reversing loop is wired.
pub fn reversing_loop(system: System) -> Diagram {
    let dcc = system == System::Dcc;
    let mut d = Diagram {
        title: lang::tr!("Boucle de retournement", "Reversing loop", "Kehrschleife").into(),
        size: (760.0, 260.0),
        ..Default::default()
    };
    let (top, low) = (70.0, 100.0);
    for y in [top, low] {
        d.rail((20.0, y), (250.0, y));
        d.rail((270.0, y), (560.0, y));
        d.rail((580.0, y), (740.0, y));
    }
    d.text((130.0, 45.0), 13.0, 0.5, lang::tr!("Voie principale", "Main line", "Hauptstrecke"));
    d.text(
        (415.0, 45.0),
        13.0,
        0.5,
        lang::tr!(
            "Boucle, isolée aux deux bouts",
            "Loop, insulated at both ends",
            "Schleife, an beiden Enden getrennt"
        ),
    );
    d.text((660.0, 45.0), 13.0, 0.5, lang::tr!("Retour à l'aiguillage", "Back to the turnout", "Zurück zur Weiche"));
    let (title, line) = if dcc {
        (
            lang::tr!("Module de boucle", "Loop module", "Kehrschleifenmodul"),
            lang::tr!(
                "inverse au passage du train",
                "reverses as the train passes",
                "polt um, wenn der Zug durchfährt"
            ),
        )
    } else {
        (
            lang::tr!("Inverseur double", "Double-pole reversing switch", "Zweipoliger Umpolschalter"),
            lang::tr!(
                "à basculer pendant que le train est dans la boucle",
                "to throw while the train is in the loop",
                "umzulegen, während der Zug in der Schleife ist"
            ),
        )
    };
    d.case((250.0, 170.0), (330.0, 64.0), title, &[line.into()]);
    d.wire(Ink::Red, true, &[(100.0, top), (100.0, 190.0), (250.0, 190.0)]);
    d.wire(Ink::Blue, true, &[(140.0, low), (140.0, 214.0), (250.0, 214.0)]);
    d.wire(Ink::Red, true, &[(380.0, 170.0), (380.0, top)]);
    d.wire(Ink::Blue, true, &[(440.0, 170.0), (440.0, low)]);
    for (at, ink) in
        [((100.0, top), Ink::Red), ((140.0, low), Ink::Blue), ((380.0, top), Ink::Red), ((440.0, low), Ink::Blue)]
    {
        d.dot(at, ink);
    }
    d.notes.push(
        lang::tr!(
            "En revenant sur elle-même, la voie met le rail + en face du rail − : sans coupure, court-circuit.",
            "Coming back on itself, the track puts the + rail opposite the − rail: without a gap, a short \
circuit.",
            "Kommt das Gleis zu sich selbst zurück, trifft die Schiene + auf die Schiene −: ohne \
             Trennstelle ein Kurzschluss."
        )
        .into(),
    );
    d.notes.push(
        lang::tr!(
            "La partie isolée doit être plus longue que le plus long train : une roue métallique relie les deux côtés.",
            "The insulated part must be longer than the longest train: a metal wheel bridges both sides.",
            "Der getrennte Teil muss länger sein als der längste Zug: Ein Metallrad überbrückt beide \
             Seiten."
        )
        .into(),
    );
    if !dcc {
        d.notes.push(lang::tr!("Ici, la boucle est un canton : son régulateur fait office d'inverseur. Réglez-le pour l'entrée, puis inversez la voie principale avant la sortie.", "Here the loop is a block: its throttle acts as the reversing switch. Set it for the way in, \
then reverse the main line before the way out.", "Hier ist die Schleife ein Block: Ihr Fahrregler dient als Umpolschalter. Stellen Sie ihn \
         für die Einfahrt ein, dann polen Sie vor der Ausfahrt die Hauptstrecke um.").into());
    }
    d
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The diagram as an SVG file, notes included.
pub fn to_svg(d: &Diagram) -> String {
    let (w, h) = d.size;
    let total = h + 50.0 + d.notes.len() as f32 * 18.0;
    let hex = |i: Ink| {
        let [r, g, b] = i.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    let mut s = String::new();
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {total}" font-family="Helvetica, Arial, sans-serif" fill="#1f2328"><rect width="{w}" height="{total}" fill="#ffffff"/>"##
    );
    let _ = writeln!(
        s,
        r#"<text x="10" y="22" font-size="16" font-weight="bold">{}</text><g transform="translate(0 30)">"#,
        esc(&d.title)
    );
    let text = |s: &mut String, (x, y): P, size: f32, anchor: f32, t: &str| {
        let a = if anchor < 0.25 {
            "start"
        } else if anchor > 0.75 {
            "end"
        } else {
            "middle"
        };
        let _ = writeln!(
            s,
            r#"<text x="{x}" y="{y}" font-size="{size}" text-anchor="{a}" dominant-baseline="central">{}</text>"#,
            esc(t)
        );
    };
    for it in &d.items {
        match it {
            Item::Wire { pts, ink, width, .. } => {
                let p: Vec<String> = pts.iter().map(|(x, y)| format!("{x},{y}")).collect();
                let _ = writeln!(
                    s,
                    r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="{width}"/>"#,
                    p.join(" "),
                    hex(*ink)
                );
            }
            Item::Case { at: (x, y), size: (cw, ch), title, lines } => {
                let _ = writeln!(
                    s,
                    r##"<rect x="{x}" y="{y}" width="{cw}" height="{ch}" rx="6" fill="#f6f7f9" stroke="#8a9098"/>"##
                );
                text(&mut s, (x + cw / 2.0, y + 14.0), 13.0, 0.5, title);
                for (i, l) in lines.iter().enumerate() {
                    text(&mut s, (x + cw / 2.0, y + 32.0 + i as f32 * 15.0), 10.5, 0.5, l);
                }
            }
            Item::Lamp { at: (x, y), ink, lit } => {
                let fill = if *lit { hex(*ink) } else { "#ffffff".into() };
                let _ = writeln!(
                    s,
                    r#"<circle cx="{x}" cy="{y}" r="9" fill="{fill}" stroke="{}" stroke-width="2"/>"#,
                    hex(*ink)
                );
            }
            Item::Resistor { at: (x, y) } => {
                let _ = writeln!(
                    s,
                    r##"<rect x="{}" y="{}" width="32" height="12" fill="#ffffff" stroke="#1f2328"/>"##,
                    x - 16.0,
                    y - 6.0
                );
            }
            Item::Diode { at: (x, y) } => {
                let _ = writeln!(
                    s,
                    r##"<path d="M{0} {1} L{0} {2} L{3} {y} Z M{3} {1} L{3} {2}" fill="#1f2328" stroke="#1f2328" stroke-width="2"/>"##,
                    x - 7.0,
                    y - 7.0,
                    y + 7.0,
                    x + 7.0
                );
            }
            Item::Contact { from, to, closed } => {
                let tip = if *closed { *to } else { (to.0 - 6.0, to.1 - 14.0) };
                let _ = writeln!(
                    s,
                    r##"<path d="M{} {} L{} {}" stroke="#1f2328" stroke-width="2.5"/>"##,
                    from.0, from.1, tip.0, tip.1
                );
            }
            Item::Coil { at: (x, y), size: (cw, ch), live } => {
                let fill = if *live { "#ffe9a8" } else { "#ffffff" };
                let _ = writeln!(
                    s,
                    r##"<rect x="{x}" y="{y}" width="{cw}" height="{ch}" fill="{fill}" stroke="#1f2328"/>"##
                );
            }
            Item::Dot { at: (x, y), ink } => {
                let _ = writeln!(s, r#"<circle cx="{x}" cy="{y}" r="4" fill="{}"/>"#, hex(*ink));
            }
            Item::Text { at, size, anchor, text: t } => text(&mut s, *at, *size, *anchor, t),
            Item::Button { at: (x, y), size: (cw, ch), label, on, .. } => {
                let fill = if *on { "#dbeafe" } else { "#ffffff" };
                let _ = writeln!(
                    s,
                    r##"<rect x="{x}" y="{y}" width="{cw}" height="{ch}" rx="5" fill="{fill}" stroke="#2563eb"/>"##
                );
                text(&mut s, (x + cw / 2.0, y + ch / 2.0), 11.0, 0.5, label);
            }
        }
    }
    s.push_str("</g>\n");
    for (i, n) in d.notes.iter().enumerate() {
        text(&mut s, (10.0, h + 44.0 + i as f32 * 18.0), 11.0, 0.0, n);
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};

    #[test]
    fn every_diagram_fits_its_sheet_and_writes_svg() {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = catalog::Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithPassingLoop, |k| {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(std::sync::Arc::new)
        })
        .unwrap();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        l.control.block_mut(b).unwrap().name = "Gare <A> & B".into();
        l.control.toggle_block_part(b, ids[3]);
        l.signals.push(crate::Signal { part: ids[3], end: 1, closed: true });
        let turnout_id = l.parts.iter().find(|p| l.def_of(p).routes.len() > 1).unwrap().id;
        l.control.motor_mut(turnout_id);
        let net = Network::build(&l, &l.analyze());
        let mut sim = Sim::default();
        sim.update_signals(&net, &l.signals);
        for system in [System::Analog, System::Dcc] {
            l.power.system = system;
            let w = Wiring::build(&l, &net);
            let all = [
                supply(&l, &w, &Power::default(), &sim),
                reversing_loop(system),
                turnout(&l, &net, &sim, turnout_id, "Entrée", true),
                signal(&l, &sim, 0),
            ];
            for d in &all {
                let inside = |(x, y): P| (0.0..=d.size.0).contains(&x) && (0.0..=d.size.1).contains(&y);
                for it in &d.items {
                    let ok = match it {
                        Item::Wire { pts, .. } => pts.iter().all(|p| inside(*p)),
                        Item::Case { at, size, .. } | Item::Coil { at, size, .. } | Item::Button { at, size, .. } => {
                            inside(*at) && inside((at.0 + size.0, at.1 + size.1))
                        }
                        Item::Contact { from, to, .. } => inside(*from) && inside(*to),
                        Item::Lamp { at, .. }
                        | Item::Resistor { at }
                        | Item::Diode { at }
                        | Item::Dot { at, .. }
                        | Item::Text { at, .. } => inside(*at),
                    };
                    assert!(ok, "{}: {it:?} leaves the sheet", d.title);
                }
                let svg = to_svg(d);
                assert!(svg.ends_with("</svg>\n") && !svg.contains("<A>"));
                assert_eq!(svg.matches("<text").count(), svg.matches("</text>").count());
            }
            // one red lamp lit, and the stop section dead in analog only
            let lit: Vec<Ink> = all[3]
                .items
                .iter()
                .filter_map(|i| if let Item::Lamp { ink, lit: true, .. } = i { Some(*ink) } else { None })
                .collect();
            assert_eq!(lit, [Ink::Red]);
            let relay = all[3]
                .items
                .iter()
                .any(|i| matches!(i, Item::Contact { from: (_, y), closed: false, .. } if *y > 220.0));
            assert_eq!(relay, system == System::Analog);
        }
    }

    #[test]
    fn a_turnout_numbered_too_high_shows_no_packet() {
        let mut l = Layout::default();
        l.power.system = System::Dcc;
        let net = Network::build(&l, &l.analyze());
        for (address, sent) in [(2048, true), (2049, false), (0, false)] {
            l.control.motor_mut(1).address = address;
            let d = turnout(&l, &net, &Sim::default(), 1, "A", false);
            let notes = d.notes.join(" ");
            assert_eq!(notes.contains("Dernier ordre"), sent, "{notes}");
            assert_eq!(notes.contains(&format!("L'adresse {address} n'existe pas")), !sent, "{notes}");
        }
    }
}
