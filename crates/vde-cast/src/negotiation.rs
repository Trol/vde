use vde_stream::{Colours, Curve, Offer, Pixel};

#[derive(Debug)]
pub struct Negotiation {
    offered: Offer,
    renewing_from: Option<(Pixel, Colours)>,
}

impl Negotiation {
    pub const fn of(offered: Offer) -> Self {
        Self {
            offered,
            renewing_from: None,
        }
    }

    pub const fn offered(&self) -> &Offer {
        &self.offered
    }

    pub const fn is_renewing(&self) -> bool {
        self.renewing_from.is_some()
    }

    pub fn held(&self, agreed: Option<(Pixel, Colours)>) -> Option<(Pixel, Colours)> {
        self.renewing_from.or(agreed)
    }

    pub fn takes(&mut self, agreed: Option<(Pixel, Colours)>, new: Offer) -> bool {
        let is_worth_offering = match (self.renewing_from, agreed) {
            (Some(_), _) => new.size != self.offered.size,
            (None, None) => new != self.offered,
            (None, Some(agreed)) => is_worth_a_new_agreement(agreed, &self.offered, &new),
        };

        if is_worth_offering {
            self.offers_anew(agreed, new);
        }

        is_worth_offering
    }

    pub fn offers_anew(&mut self, agreed: Option<(Pixel, Colours)>, new: Offer) {
        self.renewing_from = self.held(agreed);
        self.offered = new;
    }

    pub const fn forgets_the_renewal(&mut self) {
        self.renewing_from = None;
    }
}

fn is_worth_a_new_agreement(agreed: (Pixel, Colours), old: &Offer, new: &Offer) -> bool {
    let (pixel, colours) = agreed;

    let is_laid_out_anew = old
        .look(pixel, colours)
        .zip(new.look(pixel, colours))
        .is_some_and(|(old, new)| old != new);
    let holds_any_light = matches!(colours.curve, Curve::Pq | Curve::Linear);
    let is_bettered = || {
        new.looks
            .iter()
            .take_while(|look| (look.pixel, look.colours) != agreed)
            .filter(|look| pixel.is_in_yuv() || !look.pixel.is_in_yuv())
            .any(|look| old.look(look.pixel, look.colours).is_none())
    };

    old.size != new.size || is_laid_out_anew || !holds_any_light && is_bettered()
}

#[cfg(test)]
mod tests;
