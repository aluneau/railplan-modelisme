//! DCC packets, bit for bit, after the RailCommunity standards RCN-211
//! (addresses), RCN-212 (vehicle decoders) and RCN-213 (accessory decoders),
//! which match NMRA S-9.2 and S-9.2.1.

/// Highest vehicle address (14 bits, first byte 192 to 231).
pub const MAX_LOCO: u16 = 10_239;
/// Highest accessory address offered to the user.
pub const MAX_ACCESSORY: u16 = 2048;

/// Number of speed steps a decoder is driven with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Steps {
    S14,
    S28,
    #[default]
    S128,
}

impl Steps {
    pub const ALL: [Steps; 3] = [Steps::S14, Steps::S28, Steps::S128];

    /// Steps that make the locomotive move (« 128 » has 126: two codes mean stop).
    pub fn count(self) -> u8 {
        match self {
            Steps::S14 => 14,
            Steps::S28 => 28,
            Steps::S128 => 126,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Steps::S14 => "14",
            Steps::S28 => "28",
            Steps::S128 => "128",
        }
    }

    /// The step nearest a fraction (0 to 1) of top speed; anything above zero moves.
    pub fn nearest(self, fraction: f64) -> u8 {
        let n = f64::from(self.count());
        let s = (fraction.clamp(0.0, 1.0) * n).round();
        if fraction > 0.0 { s.max(1.0) as u8 } else { 0 }
    }
}

/// A packet: address and instruction bytes, then the check byte (exclusive or of the others).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet(pub Vec<u8>);

impl Packet {
    fn new(mut bytes: Vec<u8>) -> Packet {
        bytes.push(bytes.iter().fold(0, |a, b| a ^ b));
        Packet(bytes)
    }

    fn address(a: u16) -> Vec<u8> {
        // 1 to 127 fit one byte; above, 11AAAAAA AAAAAAAA
        if a < 128 { vec![a as u8] } else { vec![0xC0 | (a >> 8) as u8, a as u8] }
    }

    /// Speed and direction. `light` is only carried here with 14 steps.
    pub fn speed(address: u16, steps: Steps, step: u8, forward: bool, light: bool) -> Packet {
        let step = step.min(steps.count());
        let mut b = Self::address(address);
        match steps {
            // 01RL-GGGG: 0 stop, 1 emergency stop
            Steps::S14 => {
                let v = if step == 0 { 0 } else { step + 1 };
                b.push(0x40 | u8::from(forward) << 5 | u8::from(light) << 4 | v);
            }
            // 01RG-GGGG, the lowest speed bit comes first
            Steps::S28 => {
                let v = if step == 0 { 0 } else { step + 3 };
                b.push(0x40 | u8::from(forward) << 5 | (v & 1) << 4 | v >> 1);
            }
            // 0011-1111 RGGG-GGGG
            Steps::S128 => {
                let v = if step == 0 { 0 } else { step + 1 };
                b.extend([0x3F, u8::from(forward) << 7 | v]);
            }
        }
        Packet::new(b)
    }

    /// Functions F0 (lights) to F4: 100D-DDDD, F0 in bit 4 and F1 to F4 in bits 0 to 3.
    pub fn functions(address: u16, f: [bool; 5]) -> Packet {
        let mut b = Self::address(address);
        let bits = (1..5).fold(u8::from(f[0]) << 4, |a, i| a | u8::from(f[i]) << (i - 1));
        b.push(0x80 | bits);
        Packet::new(b)
    }

    /// Basic accessory: 10AA-AAAA 1AAA-DAAR. User address 1 is DCC address 4;
    /// `straight` (or a signal at clear) is R = 1. `None`: no decoder can have that address.
    pub fn accessory(user: u32, straight: bool) -> Option<Packet> {
        let user = u16::try_from(user).ok().filter(|u| (1..=MAX_ACCESSORY).contains(u))?;
        let a = (user + 3) % 2048;
        let first = 0x80 | (a >> 2 & 0x3F) as u8;
        let high = !(a >> 8) as u8 & 0x07; // sent inverted
        let second = 0x80 | high << 4 | 0x08 | ((a & 3) as u8) << 1 | u8::from(straight);
        Some(Packet::new(vec![first, second]))
    }

    /// Sent when there is nothing to say: the track signal also carries the power.
    pub fn idle() -> Packet {
        Packet::new(vec![0xFF, 0x00])
    }

    /// Everything as it runs on the rails: 17 synchronisation ones, then each byte after a 0, then a 1.
    pub fn bits(&self) -> Vec<bool> {
        let mut out = vec![true; 17];
        for b in &self.0 {
            out.push(false);
            out.extend((0..8).rev().map(|i| b >> i & 1 == 1));
        }
        out.push(true);
        out
    }

    /// Time on the rails (µs): a one lasts 2 × 58 µs, a zero 2 × 100 µs.
    pub fn micros(&self) -> u32 {
        self.bits().iter().map(|b| if *b { 116 } else { 200 }).sum()
    }

    /// The bytes in binary, as the standards write them.
    pub fn binary(&self) -> String {
        self.0.iter().map(|b| format!("{:04b}-{:04b}", b >> 4, b & 15)).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_match_the_standards() {
        // RCN-211: idle packet, about 6 ms with its synchronisation bits
        assert_eq!(Packet::idle().0, [0xFF, 0x00, 0xFF]);
        assert!((5000..7000).contains(&Packet::idle().micros()));
        // RCN-212 table: with 28 steps, G0 G4 G3 G2 G1 is 00010 for step 1, 10010 for 2, 11111 for 28
        let v = |s| Packet::speed(3, Steps::S28, s, true, false).0[1] & 0x1F;
        assert_eq!((v(0), v(1), v(2), v(5), v(28)), (0, 0b00010, 0b10010, 0b00100, 0b11111));
        // 128 steps: 0 stop, 1 is the emergency stop and never sent for a step
        assert_eq!(Packet::speed(3, Steps::S128, 126, true, false).0, [3, 0x3F, 0xFF, 3 ^ 0x3F ^ 0xFF]);
        assert_eq!(Packet::speed(3, Steps::S128, 1, false, false).0[2], 0x02);
        // long addresses
        assert_eq!(Packet::speed(MAX_LOCO, Steps::S128, 0, true, false).0[..2], [231, 255]);
        assert_eq!(Packet::functions(3, [true, false, true, false, false]).0[1], 0b1001_0010);
        // RCN-213 table 1 (D = 1), linear addresses
        for (user, first, second) in [
            (1, 0b1000_0001, 0b1111_1000),
            (2, 0b1000_0001, 0b1111_1010),
            (252, 0b1011_1111, 0b1111_1110),
            (253, 0b1000_0000, 0b1110_1000),
            (512, 0b1000_0000, 0b1101_1110),
            (2044, 0b1011_1111, 0b1000_1110),
            (2045, 0b1000_0000, 0b1111_1000),
        ] {
            assert_eq!(Packet::accessory(user, false).unwrap().0[..2], [first, second], "address {user}");
            assert_eq!(Packet::accessory(user, true).unwrap().0[1], second | 1);
        }
    }

    #[test]
    fn an_address_no_decoder_can_have_makes_no_packet() {
        for a in [0, 2049, 65_536 + 12, u32::MAX] {
            assert_eq!(Packet::accessory(a, true), None, "{a}");
        }
    }
}
