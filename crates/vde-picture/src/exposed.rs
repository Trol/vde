use crate::shot::Shot;

impl Shot {
    pub fn exposed(&self, decimal: impl Fn(f64) -> String) -> Option<String> {
        let share = |(top, bottom): (u32, u32)| f64::from(top) / f64::from(bottom);
        let time = self
            .exposure
            .map(share)
            .filter(|seconds| *seconds > 0.0)
            .map(|seconds| {
                if seconds < 1.0 {
                    format!("1/{:.0} s", seconds.recip())
                } else {
                    format!("{} s", decimal(seconds))
                }
            });
        let opening = self
            .f_number
            .map(|number| format!("f/{}", decimal(share(number))));
        let iso = self.iso.map(|iso| format!("ISO {iso}"));

        let told: Vec<String> = [time, opening, iso].into_iter().flatten().collect();

        (!told.is_empty()).then(|| told.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use crate::Shot;

    #[test]
    fn an_exposure_is_told_as_photographers_write_it() {
        let told = |exposure, f_number, iso| {
            Shot {
                exposure,
                f_number,
                iso,
                ..Shot::default()
            }
            .exposed(|number| format!("{number}"))
        };

        assert_eq!(
            told(Some((1, 250)), Some((28, 10)), Some(160)).as_deref(),
            Some("1/250 s · f/2.8 · ISO 160")
        );
        assert_eq!(told(Some((5, 2)), None, None).as_deref(), Some("2.5 s"));
        assert_eq!(told(None, None, None), None);
    }
}
