const METADATA: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub red_green_blue_white: [(f64, f64); 4],
    pub most_nits: f64,
    pub least_nits: f64,
}

impl Glow {
    pub(crate) fn told(&self) -> [u8; METADATA] {
        const PQ: u8 = 2;
        const CURVE_AT: usize = 4;
        const CORNERS_AT: usize = 6;
        const PARTS_OF_A_CORNER: f64 = 50_000.0;
        const PARTS_OF_A_NIT: f64 = 10_000.0;

        let whole = |value: f64| value.round() as u16;
        let corners = self
            .red_green_blue_white
            .iter()
            .flat_map(|(x, y)| [x, y])
            .map(|part| whole(part * PARTS_OF_A_CORNER));
        let light = [
            whole(self.most_nits),
            whole(self.least_nits * PARTS_OF_A_NIT),
            whole(self.most_nits),
            whole(self.most_nits),
        ];
        let mut told = [0; METADATA];

        told[CURVE_AT] = PQ;

        for (place, word) in told[CORNERS_AT..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(corners.chain(light))
        {
            *place = word.to_ne_bytes();
        }

        told
    }
}

#[cfg(test)]
mod tests {
    use super::Glow;

    #[test]
    fn a_screen_is_told_the_light_it_gets_word_by_word() {
        let told = Glow {
            red_green_blue_white: [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06), (0.3127, 0.329)],
            most_nits: 600.0,
            least_nits: 0.05,
        }
        .told();
        let words: Vec<u16> = told[6..30]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|word| u16::from_ne_bytes(*word))
            .collect();

        assert_eq!(told[..6], [0, 0, 0, 0, 2, 0]);
        assert_eq!(told[30..], [0, 0]);
        assert_eq!(
            words,
            [
                34000, 16000, 13250, 34500, 7500, 3000, 15635, 16450, 600, 500, 600, 600
            ]
        );
    }
}
